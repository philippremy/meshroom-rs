# How the models got here

Only needed for another version of SAM 3 or of `burn`. `src/sam3/*.rs` and `*.weights` are generated; do not edit them.

The ONNX files are only for the networks' code. The weights that the plugin uses are Meta's own, and `map_weights` checks that they are the same.

1. Get `vision_encoder_fp16.onnx`, `text_encoder_fp16.onnx` and `prompt_decoder_fp16.onnx` from [tepirale/sam3-ONNX](https://huggingface.co/tepirale/sam3-ONNX/tree/ea029382b0c532f8550ddbf9183a7dae7304f754/onnx), and Meta's `model.safetensors` as `../plugin.json` names it.
2. Prepare each (Python with `onnx`, `onnxruntime` and `numpy`): `python prepare.py vision_encoder_fp16.onnx vision_encoder.onnx`. It says in the script why.
3. Install the importer, `cargo install burn-onnx --version 0.22.0`, and run `onnx2burn vision_encoder.onnx generated --no-development`.
4. `python finish.py generated/vision_encoder.rs ../src/sam3/vision_encoder.rs`
5. In the plugin's folder: `cargo run --release --example map_weights -- generated/vision_encoder.bpk model.safetensors > src/sam3/vision_encoder.weights`. It finds each weight in Meta's file by its numbers, and fails if one of more than a few numbers is neither there nor a table that `src/weights.rs` works out.

The same for `text_encoder` and `prompt_decoder`. The full-precision files in between take about 7 GB.

`cargo run --release --example compare` compares the result with ONNX Runtime's. It needs that one's inputs and outputs as raw little-endian numbers, `sam_NAME_{in,logits,presence,masks}.bin`: the image as SAM 3 takes it, and what the prompt decoder gives. `src/sam3/words.txt` has the tokens of some prompts from Hugging Face's `tokenizers`; `SAM3_MODEL=FOLDER cargo test -- --ignored` compares with them.
