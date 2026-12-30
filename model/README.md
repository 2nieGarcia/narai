# Prompt box model

Test set and scorer for the prompt box's local model (issue #103), and the scores of small open
models as they come, with no training.

## Scores without training

30 December 2026, 300 messages. To pass, a model needs at least 95% right and at most 1% wrong.
**None passes.** Per message: median on an RTX 4050 laptop GPU, and on the processor alone (20 messages).

| Model | Size | Right | Wrong change | English right | Taglish right | GPU | Processor |
|---|---|---|---|---|---|---|---|
| Qwen3.5-4B-Q4_K_M | 3.0 GB | 63.0% | 34.7% | 73.3% | 41.3% | 1.09 s | 11.29 s |
| MiniCPM5-2B-Q4_K_M | 1.6 GB | 36.3% | 43.7% | 48.5% | 22.7% | 0.53 s | 5.19 s |
| granite-4.2-3b-Q4_K_M | 2.2 GB | 35.0% | 49.0% | 40.6% | 22.7% | 1.26 s | not measured |

MiniCPM5-1B and Qwen3.5-0.8B were stopped before the end, so they have no score.

The 104 wrong changes of Qwen3.5-4B:

| Mistake | Count |
|---|---|
| Changes something when it should ask | 39 |
| Renames a task instead of ticking it | 24 |
| Right actions, at least one with a date it worked out itself | 17 |
| Other actions than the right ones | 13 |
| Right actions, another field wrong | 11 |

Narai reads weekday names itself, but its instructions ask for YYYY-MM-DD. Letting a model repeat
"Sunday" may fix many of the dates without training; that is not tried yet.

The full tables are in [results](results).

## Downloads

llama.cpp b13358 (15 December 2026), official Windows builds, and models from their makers' or
llama.cpp's own pages. None of them is in the repository.

| File | Bytes | SHA-256 |
|---|---|---|
| [llama-b13358-bin-win-cuda-13.5-x64.zip](https://github.com/ggml-org/llama.cpp/releases/download/b13358/llama-b13358-bin-win-cuda-13.5-x64.zip) | 228,931,063 | `34d8e9d35d49d170597493305bf753e67e19a59f3ca3327cc416cd1ace74cb8a` |
| [cudart-llama-bin-win-cuda-13.5-x64.zip](https://github.com/ggml-org/llama.cpp/releases/download/b13358/cudart-llama-bin-win-cuda-13.5-x64.zip) | 426,314,199 | `c2bf4cc202bfbaaa7a0b75f5082457c3811326947bb216059b72839d844e9cba` |
| [llama-b13358-bin-win-cpu-x64.zip](https://github.com/ggml-org/llama.cpp/releases/download/b13358/llama-b13358-bin-win-cpu-x64.zip) | 27,351,433 | `ac4bc027dd63c53e43baf0f9eedaeeedafc0e4abe71e482c0443bbc22fc500c6` |
| [Qwen3.5-0.8B-Q8_0.gguf](https://huggingface.co/ggml-org/Qwen3.5-0.8B-GGUF/resolve/main/Qwen3.5-0.8B-Q8_0.gguf) | 833,590,240 | `49738991d8d1441056f9048043a518bf61ff8c83bb51eed9b621358f7797da30` |
| [MiniCPM5-1B-Q4_K_M.gguf](https://huggingface.co/openbmb/MiniCPM5-1B-GGUF/resolve/main/MiniCPM5-1B-Q4_K_M.gguf) | 688,065,920 | `81b64d05a23b17b34c475f42b3e72fbde62d4b92cc34541f7a8031d0752deafa` |
| [MiniCPM5-2B-Q4_K_M.gguf](https://huggingface.co/openbmb/MiniCPM5-2B-GGUF/resolve/main/MiniCPM5-2B-Q4_K_M.gguf) | 1,561,318,368 | `ec2d5801640099e97d8d7e8003ad4d81f336e757811f03a26173dddf386602fd` |
| [granite-4.2-3b-Q4_K_M.gguf](https://huggingface.co/ibm-granite/granite-4.2-3b-GGUF/resolve/main/granite-4.2-3b-Q4_K_M.gguf) | 2,244,011,552 | `e0406663965846ae22a403456eb826ccce5f450840491f71952f18a7cb78e7d5` |
| [Qwen3.5-4B-Q4_K_M.gguf](https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf) | 3,032,091,584 | `217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14` |
