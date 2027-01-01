# Third party

- **Figtree**, copyright 2022 The Figtree Project Authors (https://github.com/erikdkennedy/figtree), SIL Open Font License 1.1, see `crates/app/assets/Figtree-OFL.txt`.
- **Cascadia Mono**, copyright 2019 Microsoft Corporation, SIL Open Font License 1.1, see `crates/app/assets/CascadiaMono-OFL.txt`.
- **Rust libraries** (eframe, egui, glow, nalgebra, rayon, serde, serde_json, png, windows and what they need): MIT, Apache-2.0 or similar open licences. `cargo tree --format "{p} {l}"` lists them all.
- **Hand models** `crates/sight/models/palm.onnx` and `hand.onnx`: MediaPipe palm detection and hand landmarks by Google, as ONNX files from OpenCV Zoo (https://github.com/opencv/opencv_zoo), Apache-2.0, unchanged, see `crates/sight/models/LICENSE-APACHE.txt`.
- **SO-101**: sizes and joint limits follow the open design by TheRobotStudio, Apache-2.0. No files of it are included.

The arm, the bench and everything on it are own work, made in code.
