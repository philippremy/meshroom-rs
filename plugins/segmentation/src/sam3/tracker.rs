//! The part of SAM 3 that follows things from one frame of a video to the next, after Hugging
//! Face's `transformers` (Apache-2.0), `modeling_sam3_tracker_video.py`. The fields are called
//! as in the file with the weights, but for those in `NAMES`.
//!
//! It looks at a frame together with what it remembers of an object: masks of earlier frames
//! (`MemoryEncoder`), and a short description of what the object looks like (a pointer).

use std::f64::consts::PI;
use std::ops::Range;

use anyhow::Result;
use burn::module::Param;
use burn::nn::conv::*;
use burn::nn::*;
use burn::prelude::*;
use burn::tensor::TensorData;
use burn::tensor::activation::{gelu, relu, sigmoid};
use burn::tensor::module::attention;
use burn::tensor::ops::AttentionModuleOptions;
use burn_store::SafetensorsStore;
use plugin_neural::values;

use super::{IMAGE_SIDE, MASK_SIDE, float};
use crate::weights;

/// What differs in the names of the weights: a part of ours, and theirs.
const NAMES: [(&str, &str); 8] = [
    (".first.", ".scale_layers.0."),
    (".second.", ".scale_layers.2."),
    (".hidden.", ".layers.0."),
    ("iou_token", "iou_token.weight"),
    ("mask_tokens", "mask_tokens.weight"),
    ("obj_score_token", "obj_score_token.weight"),
    ("no_mask_embed", "no_mask_embed.weight"),
    ("not_a_point_embed", "not_a_point_embed.weight"),
];
const WIDTH: usize = 256;
/// The numbers of a memory at each place.
const MEMORY: usize = 64;
/// The side of the squares that an image's features and memories are.
const SIDE: usize = 72;
const PLACES: usize = SIDE * SIDE;
/// The side of the masks that a memory is made of.
const LARGE: usize = 4 * MASK_SIDE;
/// How many frames it remembers masks of, the one with the first mask included.
pub const MEMORIES: usize = 7;
/// How many frames it remembers pointers of.
pub const POINTERS: usize = 16;
/// The score where an object is not in the image.
const ABSENT: f64 = -1024.0;

fn linear(from: usize, to: usize, d: &Device) -> Linear {
    LinearConfig::new(from, to).init(d)
}
fn conv(from: usize, to: usize, size: usize, stride: usize, d: &Device) -> Conv2d {
    let p = if size == stride { 0 } else { size / 2 };
    Conv2dConfig::new([from, to], [size, size])
        .with_stride([stride, stride])
        .with_padding(PaddingConfig2d::Explicit(p, p, p, p))
        .init(d)
}
fn double(from: usize, to: usize, d: &Device) -> ConvTranspose2d {
    ConvTranspose2dConfig::new([from, to], [2, 2])
        .with_stride([2, 2])
        .init(d)
}
fn norm(width: usize, eps: f64, d: &Device) -> LayerNorm {
    LayerNormConfig::new(width).with_epsilon(eps).init(d)
}
fn zeros<const D: usize>(shape: [usize; D], d: &Device) -> Param<Tensor<D>> {
    Param::from_tensor(Tensor::zeros(shape, d))
}
/// Of an image's channels, at each place on its own.
fn norm_channels(norm: &LayerNorm, x: Tensor<4>) -> Tensor<4> {
    norm.forward(x.permute([0, 2, 3, 1])).permute([0, 3, 1, 2])
}
/// The places of an image one after the other.
fn places(x: Tensor<4>) -> Tensor<3> {
    x.flatten::<3>(2, 3).swap_dims(1, 2)
}
fn image(x: Tensor<3>) -> Tensor<4> {
    let [b, n, c] = x.dims();
    x.swap_dims(1, 2).reshape([b, c, n.isqrt(), n.isqrt()])
}

#[derive(Module, Debug)]
struct Attention {
    q_proj: Linear,
    k_proj: Linear,
    v_proj: Linear,
    o_proj: Linear,
    heads: usize,
}

/// Turns numbers by where they are in the image, pair by pair.
#[derive(Clone)]
struct Turn {
    cos: Tensor<4>,
    sin: Tensor<4>,
}

impl Turn {
    fn new(d: &Device) -> Self {
        let table = |wave: fn(f64) -> f64| {
            let numbers = (0..PLACES * WIDTH).map(|i| {
                let (place, k) = (i / WIDTH, i % WIDTH);
                let half = WIDTH / 2;
                let at = if k < half { place % SIDE } else { place / SIDE };
                let power = (k % half / 2 * 2) as f64 / half as f64;
                wave(at as f64 * 10_000_f64.powf(-power)) as f32
            });
            tensor(numbers.collect(), [1, 1, PLACES, WIDTH], d)
        };
        Self {
            cos: table(f64::cos),
            sin: table(f64::sin),
        }
    }

    /// Turns the first numbers, which are of whole images, and leaves the `rest` last ones.
    fn apply(&self, x: Tensor<4>, rest: usize) -> Tensor<4> {
        let [b, h, n, c] = x.dims();
        let images = (n - rest) / PLACES;
        let turned = x.clone().slice([0..b, 0..h, 0..n - rest]);
        let turned = turned.reshape([b * images, h, PLACES, c]);
        let pairs = turned.clone().reshape([b * images, h, PLACES, c / 2, 2]);
        let one = pairs.clone().slice_dim(4, 0..1);
        let other = pairs.slice_dim(4, 1..2);
        let across = Tensor::cat(vec![other.neg(), one], 4).reshape([b * images, h, PLACES, c]);
        let turned = turned * self.cos.clone() + across * self.sin.clone();
        let turned = turned.reshape([b, h, n - rest, c]);
        if rest == 0 {
            return turned;
        }
        Tensor::cat(vec![turned, x.slice([0..b, 0..h, n - rest..n])], 2)
    }
}

impl Attention {
    fn new(from: usize, inner: usize, heads: usize, d: &Device) -> Self {
        Self {
            q_proj: linear(WIDTH, inner, d),
            k_proj: linear(from, inner, d),
            v_proj: linear(from, inner, d),
            o_proj: linear(inner, WIDTH, d),
            heads,
        }
    }
    fn forward(
        &self,
        query: Tensor<3>,
        key: Tensor<3>,
        value: Tensor<3>,
        turn: Option<(&Turn, usize)>,
    ) -> Tensor<3> {
        let part = |x: Tensor<3>| {
            let [b, n, c] = x.dims();
            x.reshape([b, n, self.heads, c / self.heads])
                .swap_dims(1, 2)
        };
        let mut query = part(self.q_proj.forward(query));
        let mut key = part(self.k_proj.forward(key));
        let value = part(self.v_proj.forward(value));
        if let Some((turn, rest)) = turn {
            query = turn.apply(query, 0);
            key = turn.apply(key, rest);
        }
        let [b, h, n, c] = query.dims();
        let look = |query: Tensor<4>| {
            let options = AttentionModuleOptions {
                scale: None,
                softcap: None,
                is_causal: false,
            };
            attention(query, key.clone(), value.clone(), None, None, options)
        };
        // Bit by bit where many memories are looked at, which would take a gigabyte otherwise.
        const MOST: usize = 1296;
        let found = if key.dims()[2] > 2 * PLACES {
            Tensor::cat(query.split(MOST, 2).into_iter().map(look).collect(), 2)
        } else {
            look(query)
        };
        self.o_proj
            .forward(found.swap_dims(1, 2).reshape([b, n, h * c]))
    }
}

/// Three linear layers.
#[derive(Module, Debug)]
struct Mlp {
    proj_in: Linear,
    hidden: Linear,
    proj_out: Linear,
}
impl Mlp {
    fn new(to: usize, d: &Device) -> Self {
        Self {
            proj_in: linear(WIDTH, WIDTH, d),
            hidden: linear(WIDTH, WIDTH, d),
            proj_out: linear(WIDTH, to, d),
        }
    }
    fn forward<const D: usize>(&self, x: Tensor<D>) -> Tensor<D> {
        let x = relu(self.hidden.forward(relu(self.proj_in.forward(x))));
        self.proj_out.forward(x)
    }
}

#[derive(Module, Debug)]
struct NeckLayer {
    first: Option<ConvTranspose2d>,
    second: Option<ConvTranspose2d>,
    proj1: Conv2d,
    proj2: Conv2d,
}
/// Makes the image encoder's features ready for the tracker, in three sizes.
#[derive(Module, Debug)]
struct Neck {
    fpn_layers: Vec<NeckLayer>,
}
impl Neck {
    fn new(d: &Device) -> Self {
        let layer = |doubled: usize| NeckLayer {
            first: (doubled > 0).then(|| double(1024, 512, d)),
            second: (doubled > 1).then(|| double(512, 256, d)),
            proj1: conv(1024 >> doubled, WIDTH, 1, 1, d),
            proj2: conv(WIDTH, WIDTH, 3, 1, d),
        };
        Self {
            fpn_layers: vec![layer(2), layer(1), layer(0)],
        }
    }
    fn forward(&self, x: &Tensor<4>) -> Vec<Tensor<4>> {
        let layers = self.fpn_layers.iter().map(|layer| {
            let mut x = x.clone();
            if let Some(first) = &layer.first {
                x = first.forward(x);
            }
            if let Some(second) = &layer.second {
                x = second.forward(gelu(x));
            }
            layer.proj2.forward(layer.proj1.forward(x))
        });
        layers.collect()
    }
}

#[derive(Module, Debug)]
struct MemoryLayer {
    self_attn: Attention,
    cross_attn_image: Attention,
    linear1: Linear,
    linear2: Linear,
    layer_norm1: LayerNorm,
    layer_norm2: LayerNorm,
    layer_norm3: LayerNorm,
}
/// Brings what is remembered into the features of a frame.
#[derive(Module, Debug)]
struct MemoryAttention {
    layers: Vec<MemoryLayer>,
    layer_norm: LayerNorm,
}
impl MemoryAttention {
    fn new(d: &Device) -> Self {
        let layer = |_| MemoryLayer {
            self_attn: Attention::new(WIDTH, WIDTH, 1, d),
            cross_attn_image: Attention::new(MEMORY, WIDTH, 1, d),
            linear1: linear(WIDTH, 2048, d),
            linear2: linear(2048, WIDTH, d),
            layer_norm1: norm(WIDTH, 1e-5, d),
            layer_norm2: norm(WIDTH, 1e-5, d),
            layer_norm3: norm(WIDTH, 1e-5, d),
        };
        Self {
            layers: (0..4).map(layer).collect(),
            layer_norm: norm(WIDTH, 1e-5, d),
        }
    }
    /// `memory` with where it is from, of which the last `pointers` are not places in an image.
    fn forward(
        &self,
        mut x: Tensor<3>,
        memory: &Tensor<3>,
        positions: Tensor<3>,
        pointers: usize,
        turn: &Turn,
    ) -> Tensor<3> {
        let keys = memory.clone() + positions;
        for layer in &self.layers {
            let y = layer.layer_norm1.forward(x.clone());
            x = x + (layer.self_attn).forward(y.clone(), y.clone(), y, Some((turn, 0)));
            let y = layer.layer_norm2.forward(x.clone());
            let turn = Some((turn, pointers));
            x = x + (layer.cross_attn_image).forward(y, keys.clone(), memory.clone(), turn);
            let y = layer.layer_norm3.forward(x.clone());
            x = x + layer.linear2.forward(relu(layer.linear1.forward(y)));
        }
        self.layer_norm.forward(x)
    }
}

#[derive(Module, Debug)]
struct Shrink {
    conv: Conv2d,
    layer_norm: LayerNorm,
}
#[derive(Module, Debug)]
struct MaskDownsampler {
    layers: Vec<Shrink>,
    final_conv: Conv2d,
}
#[derive(Module, Debug)]
struct Fuse {
    depthwise_conv: Conv2d,
    layer_norm: LayerNorm,
    pointwise_conv1: Linear,
    pointwise_conv2: Linear,
    scale: Param<Tensor<1>>,
}
#[derive(Module, Debug)]
struct Fuser {
    layers: Vec<Fuse>,
}
/// Makes a memory of a frame and an object's mask in it.
#[derive(Module, Debug)]
struct MemoryEncoder {
    mask_downsampler: MaskDownsampler,
    feature_projection: Conv2d,
    memory_fuser: Fuser,
    projection: Conv2d,
}
impl MemoryEncoder {
    fn new(d: &Device) -> Self {
        let shrink = |i: u32| Shrink {
            conv: conv(4_usize.pow(i), 4_usize.pow(i + 1), 3, 2, d),
            layer_norm: norm(4_usize.pow(i + 1), 1e-6, d),
        };
        let fuse = |_| Fuse {
            depthwise_conv: Conv2dConfig::new([WIDTH, WIDTH], [7, 7])
                .with_padding(PaddingConfig2d::Explicit(3, 3, 3, 3))
                .with_groups(WIDTH)
                .init(d),
            layer_norm: norm(WIDTH, 1e-6, d),
            pointwise_conv1: linear(WIDTH, 1024, d),
            pointwise_conv2: linear(1024, WIDTH, d),
            scale: zeros([WIDTH], d),
        };
        Self {
            mask_downsampler: MaskDownsampler {
                layers: (0..4).map(shrink).collect(),
                final_conv: conv(WIDTH, WIDTH, 1, 1, d),
            },
            feature_projection: conv(WIDTH, WIDTH, 1, 1, d),
            memory_fuser: Fuser {
                layers: (0..2).map(fuse).collect(),
            },
            projection: conv(WIDTH, MEMORY, 1, 1, d),
        }
    }
    fn forward(&self, features: Tensor<4>, mut mask: Tensor<4>) -> Tensor<4> {
        for layer in &self.mask_downsampler.layers {
            mask = gelu(norm_channels(&layer.layer_norm, layer.conv.forward(mask)));
        }
        let mask = self.mask_downsampler.final_conv.forward(mask);
        let mut x = self.feature_projection.forward(features) + mask;
        for layer in &self.memory_fuser.layers {
            let y = layer.depthwise_conv.forward(x.clone());
            let y = layer.layer_norm.forward(y.permute([0, 2, 3, 1]));
            let y = gelu(layer.pointwise_conv1.forward(y));
            let y = layer.pointwise_conv2.forward(y) * layer.scale.val().reshape([1, 1, 1, WIDTH]);
            x = x + y.permute([0, 3, 1, 2]);
        }
        self.projection.forward(x)
    }
}

#[derive(Module, Debug)]
struct MaskEmbed {
    conv1: Conv2d,
    conv2: Conv2d,
    conv3: Conv2d,
    layer_norm1: LayerNorm,
    layer_norm2: LayerNorm,
}
#[derive(Module, Debug)]
struct PromptEncoder {
    mask_embed: MaskEmbed,
    no_mask_embed: Param<Tensor<2>>,
    not_a_point_embed: Param<Tensor<2>>,
}

#[derive(Module, Debug)]
struct Feed {
    proj_in: Linear,
    proj_out: Linear,
}
#[derive(Module, Debug)]
struct TwoWay {
    self_attn: Attention,
    layer_norm1: LayerNorm,
    cross_attn_token_to_image: Attention,
    layer_norm2: LayerNorm,
    mlp: Feed,
    layer_norm3: LayerNorm,
    layer_norm4: LayerNorm,
    cross_attn_image_to_token: Attention,
}
#[derive(Module, Debug)]
struct Transformer {
    layers: Vec<TwoWay>,
    final_attn_token_to_image: Attention,
    layer_norm_final_attn: LayerNorm,
}
/// Draws an object's mask.
#[derive(Module, Debug)]
struct MaskDecoder {
    iou_token: Param<Tensor<2>>,
    mask_tokens: Param<Tensor<2>>,
    obj_score_token: Param<Tensor<2>>,
    transformer: Transformer,
    upscale_conv1: ConvTranspose2d,
    upscale_conv2: ConvTranspose2d,
    upscale_layer_norm: LayerNorm,
    output_hypernetworks_mlps: Vec<Mlp>,
    iou_prediction_head: Mlp,
    conv_s0: Conv2d,
    conv_s1: Conv2d,
    pred_obj_score_head: Mlp,
}
/// Four masks, how good each is, the token of each, and whether the object is there.
struct Drawn {
    masks: Tensor<4>,
    quality: Tensor<2>,
    tokens: Tensor<3>,
    score: Tensor<2>,
}
impl MaskDecoder {
    fn new(d: &Device) -> Self {
        let small = || Attention::new(WIDTH, WIDTH / 2, 8, d);
        let layer = |_| TwoWay {
            self_attn: Attention::new(WIDTH, WIDTH, 8, d),
            layer_norm1: norm(WIDTH, 1e-5, d),
            cross_attn_token_to_image: small(),
            layer_norm2: norm(WIDTH, 1e-5, d),
            mlp: Feed {
                proj_in: linear(WIDTH, 2048, d),
                proj_out: linear(2048, WIDTH, d),
            },
            layer_norm3: norm(WIDTH, 1e-5, d),
            layer_norm4: norm(WIDTH, 1e-5, d),
            cross_attn_image_to_token: small(),
        };
        Self {
            iou_token: zeros([1, WIDTH], d),
            mask_tokens: zeros([4, WIDTH], d),
            obj_score_token: zeros([1, WIDTH], d),
            transformer: Transformer {
                layers: (0..2).map(layer).collect(),
                final_attn_token_to_image: small(),
                layer_norm_final_attn: norm(WIDTH, 1e-5, d),
            },
            upscale_conv1: double(WIDTH, 64, d),
            upscale_conv2: double(64, 32, d),
            upscale_layer_norm: norm(64, 1e-6, d),
            output_hypernetworks_mlps: (0..4).map(|_| Mlp::new(32, d)).collect(),
            iou_prediction_head: Mlp::new(4, d),
            conv_s0: conv(WIDTH, 32, 1, 1, d),
            conv_s1: conv(WIDTH, 64, 1, 1, d),
            pred_obj_score_head: Mlp::new(1, d),
        }
    }

    fn forward(&self, x: Tensor<4>, prompt: Tensor<2>, positions: &Tensor<3>, of: &Frame) -> Drawn {
        let own = [&self.obj_score_token, &self.iou_token, &self.mask_tokens];
        let mut all: Vec<Tensor<2>> = own.iter().map(|token| token.val()).collect();
        all.push(prompt);
        let start = Tensor::cat(all, 0).unsqueeze::<3>();
        let (mut tokens, mut x) = (start.clone(), places(x));
        for (i, layer) in self.transformer.layers.iter().enumerate() {
            let y = if i == 0 {
                let t = tokens.clone();
                layer.self_attn.forward(t.clone(), t.clone(), t, None)
            } else {
                let q = tokens.clone() + start.clone();
                tokens.clone() + layer.self_attn.forward(q.clone(), q, tokens, None)
            };
            tokens = layer.layer_norm1.forward(y);
            let (q, k) = (
                tokens.clone() + start.clone(),
                x.clone() + positions.clone(),
            );
            let y = (layer.cross_attn_token_to_image).forward(q, k.clone(), x.clone(), None);
            tokens = layer.layer_norm2.forward(tokens + y);
            let y = layer.mlp.proj_in.forward(tokens.clone());
            let y = layer.mlp.proj_out.forward(relu(y));
            tokens = layer.layer_norm3.forward(tokens + y);
            let q = tokens.clone() + start.clone();
            let y = (layer.cross_attn_image_to_token).forward(k, q, tokens.clone(), None);
            x = layer.layer_norm4.forward(x + y);
        }
        let last = &self.transformer.final_attn_token_to_image;
        let (q, k) = (tokens.clone() + start, x.clone() + positions.clone());
        let y = tokens + last.forward(q, k, x.clone(), None);
        let tokens = self.transformer.layer_norm_final_attn.forward(y);

        let x = self.upscale_conv1.forward(image(x)) + of.middle.clone();
        let x = gelu(norm_channels(&self.upscale_layer_norm, x));
        let x = gelu(self.upscale_conv2.forward(x) + of.large.clone());
        let token = |i: usize| tokens.clone().slice_dim(1, i..i + 1);
        let weights = (0..4).map(|i| self.output_hypernetworks_mlps[i].forward(token(2 + i)));
        let weights = Tensor::cat(weights.collect(), 1);
        let masks = weights.matmul(x.flatten::<3>(2, 3));
        let quality = self.iou_prediction_head.forward(token(1));
        Drawn {
            masks: masks.reshape([1, 4, MASK_SIDE, MASK_SIDE]),
            quality: sigmoid(quality).squeeze_dim(1),
            tokens: tokens.clone().slice_dim(1, 2..6),
            score: self.pred_obj_score_head.forward(token(0)).squeeze_dim(1),
        }
    }
}

#[derive(Module, Debug)]
struct Model {
    prompt_encoder: PromptEncoder,
    mask_decoder: MaskDecoder,
    memory_attention: MemoryAttention,
    memory_encoder: MemoryEncoder,
    mask_downsample: Conv2d,
    object_pointer_proj: Mlp,
    temporal_positional_encoding_projection_layer: Linear,
    memory_temporal_positional_encoding: Param<Tensor<4>>,
    no_memory_embedding: Param<Tensor<3>>,
    no_object_pointer: Param<Tensor<2>>,
    occlusion_spatial_embedding_parameter: Param<Tensor<2>>,
}
impl Model {
    fn new(d: &Device) -> Self {
        Self {
            prompt_encoder: PromptEncoder {
                mask_embed: MaskEmbed {
                    conv1: conv(1, 4, 2, 2, d),
                    conv2: conv(4, 16, 2, 2, d),
                    conv3: conv(16, WIDTH, 1, 1, d),
                    layer_norm1: norm(4, 1e-6, d),
                    layer_norm2: norm(16, 1e-6, d),
                },
                no_mask_embed: zeros([1, WIDTH], d),
                not_a_point_embed: zeros([1, WIDTH], d),
            },
            mask_decoder: MaskDecoder::new(d),
            memory_attention: MemoryAttention::new(d),
            memory_encoder: MemoryEncoder::new(d),
            mask_downsample: conv(1, 1, 4, 4, d),
            object_pointer_proj: Mlp::new(WIDTH, d),
            temporal_positional_encoding_projection_layer: linear(WIDTH, MEMORY, d),
            memory_temporal_positional_encoding: zeros([MEMORIES, 1, 1, MEMORY], d),
            no_memory_embedding: zeros([1, 1, WIDTH], d),
            no_object_pointer: zeros([1, WIDTH], d),
            occlusion_spatial_embedding_parameter: zeros([1, MEMORY], d),
        }
    }
}

/// A frame as the tracker sees it.
pub struct Frame {
    large: Tensor<4>,
    middle: Tensor<4>,
    small: Tensor<4>,
}

/// What an object looks like, in a few numbers.
#[derive(Clone)]
pub struct Pointer(Tensor<2>);
/// A frame with an object's mask, as it is remembered.
#[derive(Clone)]
pub struct Memory(Tensor<3>);

impl Pointer {
    pub fn numbers(&self) -> Result<Vec<f32>> {
        values(self.0.clone())
    }
}
impl Memory {
    pub fn numbers(&self) -> Result<Vec<f32>> {
        values(self.0.clone())
    }
}

/// An object found again.
pub struct Followed {
    /// Positive where it is, `MASK_SIDE` rows of as many values.
    pub logits: Vec<f32>,
    /// Positive if it is in the image.
    pub score: f32,
    /// How well the mask fits it, from 0 to 1, as estimated.
    pub quality: f32,
    pub pointer: Pointer,
}

pub struct Tracker {
    device: Device,
    neck: Neck,
    model: Model,
    turn: Turn,
    /// Where things are: in an image for the attention to memories and for drawing masks, and in
    /// a memory.
    places: Tensor<3>,
    drawing_places: Tensor<3>,
    memory_places: Tensor<3>,
}

fn tensor<const D: usize>(numbers: Vec<f32>, shape: [usize; D], d: &Device) -> Tensor<D> {
    Tensor::from_data(TensorData::new(numbers, shape), (d, float()))
}

/// Linear between the values' centres, along one side of a square: a matrix with `to` rows.
fn enlarging(from: usize, to: usize) -> Vec<f32> {
    let mut m = vec![0.0; from * to];
    for (row, m) in m.chunks_exact_mut(from).enumerate() {
        let at = (row as f64 + 0.5) * from as f64 / to as f64 - 0.5;
        let at = at.clamp(0.0, (from - 1) as f64);
        let (low, part) = (at.floor() as usize, at - at.floor());
        m[low] += (1.0 - part) as f32;
        m[(low + 1).min(from - 1)] += part as f32;
    }
    m
}

impl Tracker {
    pub fn load(file: &mut SafetensorsStore, device: &Device) -> Result<Self> {
        let mut neck = Neck::new(device);
        weights::load_named(&mut neck, file, "tracker_neck.", &NAMES, float())?;
        let mut model = Model::new(device);
        weights::load_named(&mut model, file, "tracker_model.", &NAMES, float())?;
        let waves = weights::numbers(
            file,
            "tracker_model.shared_image_embedding.positional_embedding",
        )?;
        let half = WIDTH / 2;
        let drawing = (0..PLACES * WIDTH).map(|i| {
            let (place, k) = (i / WIDTH, i % WIDTH);
            let at = |n: usize| 2.0 * (n as f64 + 0.5) / SIDE as f64 - 1.0;
            let angle = at(place % SIDE) * f64::from(waves[k % half])
                + at(place / SIDE) * f64::from(waves[half + k % half]);
            let angle = 2.0 * PI * angle;
            (if k < half { angle.sin() } else { angle.cos() }) as f32
        });
        let position = |planes: usize| {
            let table = weights::position(planes, SIDE);
            places(tensor(table, [1, planes, SIDE, SIDE], device))
        };
        Ok(Self {
            turn: Turn::new(device),
            places: position(WIDTH),
            drawing_places: tensor(drawing.collect(), [1, PLACES, WIDTH], device),
            memory_places: position(MEMORY),
            device: device.clone(),
            neck,
            model,
        })
    }

    /// A frame, from the image encoder's features.
    pub fn frame(&self, features: &Tensor<4>) -> Frame {
        let sizes = self.neck.forward(features);
        let decoder = &self.model.mask_decoder;
        Frame {
            large: decoder.conv_s0.forward(sizes[0].clone()),
            middle: decoder.conv_s1.forward(sizes[1].clone()),
            small: sizes[2].clone(),
        }
    }

    /// Another size for a square image, linear between the values' centres.
    fn resize(&self, x: Tensor<4>, to: usize) -> Tensor<4> {
        let from = x.dims()[2];
        let m = tensor(enlarging(from, to), [1, 1, to, from], &self.device);
        m.clone().matmul(x).matmul(m.swap_dims(2, 3))
    }

    fn mask(&self, logits: &[f32], side: usize) -> Tensor<4> {
        let mask = tensor(logits.to_vec(), [1, 1, MASK_SIDE, MASK_SIDE], &self.device);
        self.resize(mask, side)
    }

    /// The pointer to an object, given its mask in this frame.
    pub fn describe(&self, frame: &Frame, logits: &[f32]) -> Result<Pointer> {
        if !logits.iter().any(|&v| v > 0.0) {
            return Ok(Pointer(self.model.no_object_pointer.val()));
        }
        let mask = self.mask(logits, IMAGE_SIDE).greater_elem(0.0).float();
        let mask = self.model.mask_downsample.forward(mask.cast(float()));
        let mask = self.resize(mask, MASK_SIDE);
        let embed = &self.model.prompt_encoder.mask_embed;
        let y = gelu(norm_channels(&embed.layer_norm1, embed.conv1.forward(mask)));
        let y = gelu(norm_channels(&embed.layer_norm2, embed.conv2.forward(y)));
        let x = frame.small.clone() + embed.conv3.forward(y);
        // The first of the four masks is for when there is no doubt about what is meant.
        Ok(self.draw(frame, x, 0..1)?.pointer)
    }

    /// A frame with an object's mask, to be remembered. `sure` if the mask was given and not
    /// drawn here: then only where it is counts, and not how clearly.
    pub fn remember(&self, frame: &Frame, logits: &[f32], sure: bool) -> Memory {
        let mask = self.mask(logits, LARGE);
        let mask = if sure {
            mask.greater_elem(0.0).float().cast(float())
        } else {
            sigmoid(mask)
        };
        let encoder = &self.model.memory_encoder;
        let mut memory = places(encoder.forward(frame.small.clone(), mask * 20.0 - 10.0));
        if !logits.iter().any(|&v| v > 0.0) {
            let absent = &self.model.occlusion_spatial_embedding_parameter;
            memory = memory + absent.val().unsqueeze::<3>();
        }
        Memory(memory)
    }

    /// Looks for an object in a frame, with what is remembered of it: masks, with how many
    /// frames ago that was, or 0 for those that were given; and pointers, with how many frames
    /// ago, in parts of the most that it could be.
    pub fn follow(
        &self,
        frame: &Frame,
        memories: &[(usize, &Memory)],
        pointers: &[(f64, &Pointer)],
    ) -> Result<Followed> {
        let model = &self.model;
        let mut all: Vec<Tensor<3>> = Vec::new();
        let mut positions = Vec::new();
        for &(ago, memory) in memories {
            all.push(memory.0.clone());
            let row = (ago + MEMORIES - 1) % MEMORIES;
            let time = model.memory_temporal_positional_encoding.val();
            let time = time.slice_dim(0, row..row + 1).reshape([1, 1, MEMORY]);
            positions.push(self.memory_places.clone() + time);
        }
        const PARTS: usize = WIDTH / MEMORY;
        if !pointers.is_empty() {
            let n = pointers.len();
            let half = WIDTH / 2;
            let waves = pointers.iter().flat_map(|&(ago, _)| {
                (0..WIDTH).map(move |k| {
                    let angle = ago / 10_000_f64.powf((k % half / 2 * 2) as f64 / half as f64);
                    (if k < half { angle.sin() } else { angle.cos() }) as f32
                })
            });
            let waves = tensor(waves.collect(), [n, 1, WIDTH], &self.device);
            let time = model
                .temporal_positional_encoding_projection_layer
                .forward(waves);
            let time = time.repeat_dim(1, PARTS).reshape([1, n * PARTS, MEMORY]);
            let numbers = pointers.iter().map(|(_, pointer)| pointer.0.clone());
            let numbers = Tensor::cat(numbers.collect(), 0);
            all.push(numbers.reshape([1, n * PARTS, MEMORY]));
            positions.push(time);
        }
        let x = places(frame.small.clone()) + self.places.clone() * 0.1;
        let x = model.memory_attention.forward(
            x,
            &Tensor::cat(all, 1),
            Tensor::cat(positions, 1),
            pointers.len() * PARTS,
            &self.turn,
        );
        let nothing = model.prompt_encoder.no_mask_embed.val();
        self.draw(frame, image(x) + nothing.reshape([1, WIDTH, 1, 1]), 1..4)
    }

    /// Draws the mask of the object that the features `x` are about: the best one of `choice`.
    fn draw(&self, frame: &Frame, x: Tensor<4>, choice: Range<usize>) -> Result<Followed> {
        let nowhere = self.model.prompt_encoder.not_a_point_embed.val();
        let prompt = nowhere.repeat_dim(0, 2);
        let decoder = &self.model.mask_decoder;
        let drawn = decoder.forward(x, prompt, &self.drawing_places, frame);
        let score = values(drawn.score)?[0];
        let quality = values(drawn.quality)?;
        let better = |a: usize, b: usize| if quality[b] > quality[a] { b } else { a };
        let best = choice.reduce(better).expect("there is a choice");
        let quality = quality[best];
        if score <= 0.0 {
            return Ok(Followed {
                logits: vec![ABSENT as f32; MASK_SIDE * MASK_SIDE],
                score,
                quality,
                pointer: Pointer(self.model.no_object_pointer.val()),
            });
        }
        let token = drawn.tokens.slice_dim(1, best..best + 1).squeeze_dim(1);
        Ok(Followed {
            logits: values(drawn.masks.slice_dim(1, best..best + 1))?,
            score,
            quality,
            pointer: Pointer(self.model.object_pointer_proj.forward(token)),
        })
    }
}
