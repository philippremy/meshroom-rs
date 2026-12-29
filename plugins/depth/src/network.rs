//! Depth Anything 3 Metric, after its own code (Apache-2.0): the plain transformer DINOv2, and a
//! head that makes the depths and the sky of its features. The fields are called as in the file
//! with the weights, but for those in `NAMES`.

use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use burn::module::Param;
use burn::nn::conv::*;
use burn::nn::*;
use burn::prelude::*;
use burn::tensor::activation::{gelu, relu, softmax};
use burn::tensor::{DType, TensorData};
use burn_store::{ModuleSnapshot, PyTorchToBurnAdapter, SafetensorsStore};
use plugin_neural::{gpu, values};

/// The side of the squares it cuts an image into.
pub const PATCH: usize = 14;
/// The focal length, in pixels, for which its depths are meters.
pub const FOCAL: f64 = 300.0;
/// From which value on a pixel is sky.
const SKY: f32 = 0.3;
/// The file of the model, as the plugin's description downloads it.
const MODEL: &str = "model.safetensors";
/// What differs in the names of the weights.
const NAMES: [(&str, &str); 9] = [
    (r"^model\.", ""),
    (r"^backbone\.pretrained\.", "backbone."),
    (r"output_conv2\.0\.", "output_conv2.first."),
    (r"output_conv2\.2\.", "output_conv2.last."),
    (r"resize_layers\.0\.", "resize_layers.x4."),
    (r"resize_layers\.1\.", "resize_layers.x2."),
    (r"resize_layers\.3\.", "resize_layers.half."),
    (r"resConfUnit1\.", "side."),
    (r"resConfUnit2\.", "main."),
];
const WIDTH: usize = 1024;
const HEADS: usize = 16;
const BLOCKS: usize = 24;
/// The blocks whose results the head uses.
const TAKEN: [usize; 4] = [4, 11, 17, 23];
/// The model learned where patches are on a square of this many.
const SIDE: usize = 37;

#[derive(Module, Debug)]
struct Scale {
    gamma: Param<Tensor<1>>,
}
#[derive(Module, Debug)]
struct Attention {
    qkv: Linear,
    proj: Linear,
}
#[derive(Module, Debug)]
struct Mlp {
    fc1: Linear,
    fc2: Linear,
}
#[derive(Module, Debug)]
struct Block {
    norm1: LayerNorm,
    attn: Attention,
    ls1: Scale,
    norm2: LayerNorm,
    mlp: Mlp,
    ls2: Scale,
}
#[derive(Module, Debug)]
struct Embed {
    proj: Conv2d,
}
#[derive(Module, Debug)]
struct Backbone {
    patch_embed: Embed,
    cls_token: Param<Tensor<3>>,
    pos_embed: Param<Tensor<3>>,
    blocks: Vec<Block>,
    norm: LayerNorm,
}

#[derive(Module, Debug)]
struct Residual {
    conv1: Conv2d,
    conv2: Conv2d,
}
#[derive(Module, Debug)]
struct Fusion {
    out_conv: Conv2d,
    side: Option<Residual>,
    main: Residual,
}
#[derive(Module, Debug)]
struct Output {
    first: Conv2d,
    last: Conv2d,
}
#[derive(Module, Debug)]
struct Resize {
    x4: ConvTranspose2d,
    x2: ConvTranspose2d,
    half: Conv2d,
}
#[derive(Module, Debug)]
struct Scratch {
    layer1_rn: Conv2d,
    layer2_rn: Conv2d,
    layer3_rn: Conv2d,
    layer4_rn: Conv2d,
    refinenet1: Fusion,
    refinenet2: Fusion,
    refinenet3: Fusion,
    refinenet4: Fusion,
    output_conv1: Conv2d,
    output_conv2: Output,
    sky_output_conv2: Output,
}
#[derive(Module, Debug)]
struct Head {
    projects: Vec<Conv2d>,
    resize_layers: Resize,
    scratch: Scratch,
}
#[derive(Module, Debug)]
struct Model {
    backbone: Backbone,
    head: Head,
}

fn conv(from: usize, to: usize, size: usize, stride: usize, bias: bool, d: &Device) -> Conv2d {
    let p = if size == 3 { 1 } else { 0 };
    Conv2dConfig::new([from, to], [size, size])
        .with_stride([stride, stride])
        .with_padding(PaddingConfig2d::Explicit(p, p, p, p))
        .with_bias(bias)
        .init(d)
}
fn norm(eps: f64, d: &Device) -> LayerNorm {
    LayerNormConfig::new(WIDTH).with_epsilon(eps).init(d)
}
fn linear(a: usize, b: usize, d: &Device) -> Linear {
    LinearConfig::new(a, b).init(d)
}

impl Block {
    fn new(d: &Device) -> Self {
        let scale = || Scale {
            gamma: Param::from_tensor(Tensor::ones([WIDTH], d)),
        };
        Self {
            norm1: norm(1e-6, d),
            attn: Attention {
                qkv: linear(WIDTH, WIDTH * 3, d),
                proj: linear(WIDTH, WIDTH, d),
            },
            ls1: scale(),
            norm2: norm(1e-6, d),
            mlp: Mlp {
                fc1: linear(WIDTH, WIDTH * 4, d),
                fc2: linear(WIDTH * 4, WIDTH, d),
            },
            ls2: scale(),
        }
    }
    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let y = self.attn.forward(self.norm1.forward(x.clone()));
        let x = x + y * self.ls1.gamma.val().reshape([1, 1, WIDTH]);
        let y = self
            .mlp
            .fc2
            .forward(gelu(self.mlp.fc1.forward(self.norm2.forward(x.clone()))));
        x + y * self.ls2.gamma.val().reshape([1, 1, WIDTH])
    }
}
impl Attention {
    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let [b, n, c] = x.dims();
        let size = c / HEADS;
        let part = |t: Tensor<3>| t.reshape([b, n, HEADS, size]).swap_dims(1, 2);
        let [q, k, v]: [Tensor<3>; 3] = self
            .qkv
            .forward(x)
            .chunk(3, 2)
            .try_into()
            .expect("three parts");
        let q = part(q) * (size as f64).powf(-0.5);
        let weights = softmax(q.matmul(part(k).swap_dims(2, 3)), 3);
        self.proj
            .forward(weights.matmul(part(v)).swap_dims(1, 2).reshape([b, n, c]))
    }
}

/// Resampling of one axis as a matrix with `to` rows.
fn matrix(from: usize, to: usize, weight: impl Fn(usize) -> Vec<(i64, f64)>) -> TensorData {
    let mut m = vec![0f32; from * to];
    for row in 0..to {
        for (at, w) in weight(row) {
            m[row * from + at.clamp(0, from as i64 - 1) as usize] += w as f32;
        }
    }
    TensorData::new(m, [1, 1, to, from])
}
fn resample(x: Tensor<4>, rows: TensorData, columns: TensorData) -> Tensor<4> {
    let (d, t) = (x.device(), x.dtype());
    let load = |m| Tensor::<4>::from_data(m, (&d, t));
    load(rows).matmul(x).matmul(load(columns).swap_dims(2, 3))
}
/// Linear, with the corners' centres on each other (`align_corners`).
fn enlarge(x: Tensor<4>, size: [usize; 2]) -> Tensor<4> {
    let [_, _, h, w] = x.dims();
    let axis = |from: usize, to: usize| {
        matrix(from, to, |i| {
            let at = if to > 1 {
                i as f64 * (from - 1) as f64 / (to - 1) as f64
            } else {
                0.0
            };
            let low = at.floor();
            vec![(low as i64, 1.0 - (at - low)), (low as i64 + 1, at - low)]
        })
    };
    resample(x, axis(h, size[0]), axis(w, size[1]))
}
/// PyTorch's bicubic, with the odd scale that the model was trained with.
fn positions(x: Tensor<4>, size: [usize; 2]) -> Tensor<4> {
    let axis = |to: usize| {
        matrix(SIDE, to, |i| {
            const A: f64 = -0.75;
            let at = (i as f64 + 0.5) / ((to as f64 + 0.1) / SIDE as f64) - 0.5;
            let (low, t) = (at.floor(), at - at.floor());
            let near = |x: f64| ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
            let far = |x: f64| ((A * x - 5.0 * A) * x + 8.0 * A) * x - 4.0 * A;
            let low = low as i64;
            vec![
                (low - 1, far(t + 1.0)),
                (low, near(t)),
                (low + 1, near(1.0 - t)),
                (low + 2, far(2.0 - t)),
            ]
        })
    };
    resample(x, axis(size[0]), axis(size[1]))
}

impl Backbone {
    fn forward(&self, image: Tensor<4>) -> Vec<Tensor<3>> {
        let x = self.patch_embed.proj.forward(image);
        let [b, c, h, w] = x.dims();
        let x = x.reshape([b, c, h * w]).swap_dims(1, 2);
        let at = self.pos_embed.val();
        let first = at.clone().slice([0..1, 0..1, 0..c]);
        let rest = at
            .slice([0..1, 1..1 + SIDE * SIDE, 0..c])
            .swap_dims(1, 2)
            .reshape([1, c, SIDE, SIDE]);
        let rest = if [h, w] == [SIDE; 2] {
            rest
        } else {
            positions(rest, [h, w])
        };
        let x = x + rest.reshape([1, c, h * w]).swap_dims(1, 2);
        let mut x = Tensor::cat(vec![(self.cls_token.val() + first).repeat_dim(0, b), x], 1);
        let mut taken = Vec::new();
        for (i, block) in self.blocks.iter().enumerate() {
            x = block.forward(x);
            if TAKEN.contains(&i) {
                let y = self
                    .norm
                    .forward(x.clone())
                    .slice([0..b, 1..1 + h * w, 0..c]);
                taken.push(y);
            }
        }
        taken
    }
}
impl Residual {
    fn new(d: &Device) -> Self {
        Self {
            conv1: conv(256, 256, 3, 1, true, d),
            conv2: conv(256, 256, 3, 1, true, d),
        }
    }
    fn forward(&self, x: Tensor<4>) -> Tensor<4> {
        self.conv2
            .forward(relu(self.conv1.forward(relu(x.clone()))))
            + x
    }
}
impl Fusion {
    fn new(with_side: bool, d: &Device) -> Self {
        Self {
            out_conv: conv(256, 256, 1, 1, true, d),
            side: with_side.then(|| Residual::new(d)),
            main: Residual::new(d),
        }
    }
    fn forward(&self, x: Tensor<4>, side: Option<Tensor<4>>, size: [usize; 2]) -> Tensor<4> {
        let x = match (side, &self.side) {
            (Some(s), Some(unit)) => x + unit.forward(s),
            _ => x,
        };
        self.out_conv.forward(enlarge(self.main.forward(x), size))
    }
}
impl Output {
    fn new(d: &Device) -> Self {
        Self {
            first: conv(128, 32, 3, 1, true, d),
            last: conv(32, 1, 1, 1, true, d),
        }
    }
    fn forward(&self, x: Tensor<4>) -> Tensor<4> {
        self.last.forward(relu(self.first.forward(x)))
    }
}
impl Model {
    fn new(d: &Device) -> Self {
        let up = |c: usize, s: usize| {
            ConvTranspose2dConfig::new([c, c], [s, s])
                .with_stride([s, s])
                .init(d)
        };
        Self {
            backbone: Backbone {
                patch_embed: Embed {
                    proj: Conv2dConfig::new([3, WIDTH], [PATCH, PATCH])
                        .with_stride([PATCH, PATCH])
                        .init(d),
                },
                cls_token: Param::from_tensor(Tensor::zeros([1, 1, WIDTH], d)),
                pos_embed: Param::from_tensor(Tensor::zeros([1, 1 + SIDE * SIDE, WIDTH], d)),
                blocks: (0..BLOCKS).map(|_| Block::new(d)).collect(),
                norm: norm(1e-5, d),
            },
            head: Head {
                projects: [256, 512, 1024, 1024]
                    .map(|c| conv(WIDTH, c, 1, 1, true, d))
                    .into(),
                resize_layers: Resize {
                    x4: up(256, 4),
                    x2: up(512, 2),
                    half: conv(1024, 1024, 3, 2, true, d),
                },
                scratch: Scratch {
                    layer1_rn: conv(256, 256, 3, 1, false, d),
                    layer2_rn: conv(512, 256, 3, 1, false, d),
                    layer3_rn: conv(1024, 256, 3, 1, false, d),
                    layer4_rn: conv(1024, 256, 3, 1, false, d),
                    refinenet1: Fusion::new(true, d),
                    refinenet2: Fusion::new(true, d),
                    refinenet3: Fusion::new(true, d),
                    refinenet4: Fusion::new(false, d),
                    output_conv1: conv(256, 128, 3, 1, true, d),
                    output_conv2: Output::new(d),
                    sky_output_conv2: Output::new(d),
                },
            },
        }
    }
    /// The depths, for a focal length of `FOCAL` pixels, and how much each pixel is sky.
    fn forward(&self, image: Tensor<4>) -> [Tensor<4>; 2] {
        let [b, _, height, width] = image.dims();
        let (h, w) = (height / PATCH, width / PATCH);
        let head = &self.head;
        let levels: Vec<Tensor<4>> = (self.backbone.forward(image).into_iter().zip(&head.projects))
            .map(|(x, project)| project.forward(x.swap_dims(1, 2).reshape([b, WIDTH, h, w])))
            .collect();
        let [l1, l2, l3, l4]: [Tensor<4>; 4] = levels.try_into().expect("four levels");
        let l4 = head.resize_layers.half.forward(l4);
        let l2 = head.resize_layers.x2.forward(l2);
        let l1 = head.resize_layers.x4.forward(l1);
        let s = &head.scratch;
        let x = s.refinenet4.forward(s.layer4_rn.forward(l4), None, [h, w]);
        let x = s
            .refinenet3
            .forward(x, Some(s.layer3_rn.forward(l3)), [h * 2, w * 2]);
        let x = s
            .refinenet2
            .forward(x, Some(s.layer2_rn.forward(l2)), [h * 4, w * 4]);
        let x = s
            .refinenet1
            .forward(x, Some(s.layer1_rn.forward(l1)), [h * 8, w * 8]);
        let x = enlarge(s.output_conv1.forward(x), [h * PATCH, w * PATCH]);
        [
            s.output_conv2.forward(x.clone()).exp(),
            relu(s.sky_output_conv2.forward(x)),
        ]
    }
}

/// The network, on the GPU.
pub struct Network {
    device: Device,
    model: Model,
}

impl Network {
    /// Loads it from the folder its file is in.
    pub fn load(folder: &Path) -> Result<Self> {
        let file = folder.join(MODEL);
        ensure!(
            file.is_file(),
            "Depth Anything 3 is not in '{}': there is no {MODEL}. It has to be the folder with \
             the file of DA3METRIC-LARGE, as Meshroom downloads it.",
            folder.display()
        );
        // Not in half precision, which changes depths by up to 3 % and saves little time.
        let (device, _) = gpu::open("Depth", false)?;
        let mut model = Model::new(&device);
        let mut store = SafetensorsStore::from_file(&file).with_from_adapter(PyTorchToBurnAdapter);
        for (theirs, ours) in NAMES {
            store = store.with_key_remapping(theirs, ours);
        }
        let result = (model.load_from(&mut store))
            .map_err(|e| anyhow!("{e}"))
            .with_context(|| format!("cannot load '{}'", file.display()))?;
        ensure!(
            result.errors.is_empty() && result.missing.is_empty() && result.unused.is_empty(),
            "'{}' does not fit the model: {} errors, {} weights missing, {} not used",
            file.display(),
            result.errors.len(),
            result.missing.len(),
            result.unused.len()
        );
        Ok(Self { device, model })
    }

    /// The depth of each pixel of an image, prepared as [`crate::picture`] does, for a focal
    /// length of [`FOCAL`] pixels; infinite where there is sky.
    pub fn depth(&self, image: Vec<f32>, (width, height): (usize, usize)) -> Result<Vec<f32>> {
        let [mut depth, sky] = self.run(image, (width, height))?;
        for (depth, sky) in depth.iter_mut().zip(sky) {
            if sky >= SKY {
                *depth = f32::INFINITY;
            }
        }
        Ok(depth)
    }

    /// The depths and the sky as the network gives them.
    pub fn run(&self, image: Vec<f32>, (width, height): (usize, usize)) -> Result<[Vec<f32>; 2]> {
        let data = TensorData::new(image, [1, 3, height, width]);
        let [depth, sky] = self
            .model
            .forward(Tensor::from_data(data, (&self.device, DType::F32)));
        Ok([values(depth)?, values(sky)?])
    }
}
