# Third-party notices

Tabwise is MIT licensed ([LICENSE](LICENSE)). The Mac app includes the following open source software, each under its
own license, which the linked repository holds in full.

| Component | Used for | License |
|---|---|---|
| [llama.cpp](https://github.com/ggml-org/llama.cpp) (the ggml authors), through [llama.swift](https://github.com/mattt/llama.swift) (Mattt) | Running GGUF models | MIT |
| [EventSource](https://github.com/mattt/EventSource) (Mattt) | Streamed answers | MIT |
| [MLX Swift](https://github.com/ml-explore/mlx-swift) and [MLX Swift LM](https://github.com/ml-explore/mlx-swift-lm) (ml-explore) | Running MLX models, training the personal adapter | MIT |
| [Sparkle](https://github.com/sparkle-project/Sparkle) (the Sparkle Project) | Updates | MIT |
| [yyjson](https://github.com/ibireme/yyjson) (YaoYuan) | JSON parsing | MIT |
| [swift-huggingface](https://github.com/huggingface/swift-huggingface) and [swift-transformers](https://github.com/huggingface/swift-transformers) (Hugging Face) | Downloading models, tokenizers | Apache-2.0 |
| [swift-jinja](https://github.com/huggingface/swift-jinja) (Hugging Face) | Chat templates | Apache-2.0 |
| [swift-crypto](https://github.com/apple/swift-crypto) and [swift-asn1](https://github.com/apple/swift-asn1) (Apple) | Cryptography | Apache-2.0 (swift-crypto also carries BoringSSL's licenses) |
| [swift-collections](https://github.com/apple/swift-collections) and [swift-numerics](https://github.com/apple/swift-numerics) (Apple) | Data structures, math | Apache-2.0 |

[swift-syntax](https://github.com/swiftlang/swift-syntax) and
[swift-argument-parser](https://github.com/apple/swift-argument-parser) (Apache-2.0) are only used while building.

The Windows app uses Rust crates and npm packages listed in `windows/Cargo.lock` and `windows/package-lock.json`, each
under its own license (mostly MIT or Apache-2.0), and Tauri with its updater plugin (MIT or Apache-2.0).

## NOTICE files

The Apache-2.0 components with a NOTICE file:

> **The SwiftCrypto Project.** Copyright 2019 The SwiftCrypto Project. Licensed under the Apache License, version 2.0.
> This product contains test vectors from Google's wycheproof project and a derivation of various files from SwiftNIO.

> **The SwiftASN1 Project.** Copyright 2022 The SwiftASN1 Project. Licensed under the Apache License, version 2.0.
> This product contains derivations of various scripts from SwiftNIO.
