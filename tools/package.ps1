# Builds the program and puts it with all licences into dist/mimicwright-windows-x64.zip.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
# Built for a named target, so that these flags do not disturb the usual build: no paths of this
# computer inside the program, and no need for the runtime of Visual C++ on the other one.
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
$sysroot = rustc --print sysroot
$before = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "-Ctarget-feature=+crt-static"
    "--remap-path-prefix=$cargo\registry\src=crates"
    "--remap-path-prefix=$sysroot=rust"
    "--remap-path-prefix=$root=mimicwright"
    if ($env:CARGO_TARGET_DIR) {
        "--remap-path-prefix=$env:CARGO_TARGET_DIR=build"
        "--remap-path-prefix=$($env:CARGO_TARGET_DIR.Replace('/', '\'))=build"
    }
) -join [char]0x1f
$target = "x86_64-pc-windows-msvc"
# Cargo tells its progress as if it were an error. Only its exit code counts.
$ErrorActionPreference = "Continue"
cargo build -j 6 --release --locked -p mimicwright --bins --target $target --manifest-path "$root/Cargo.toml"
$ErrorActionPreference = "Stop"
if ($LASTEXITCODE -ne 0) { throw "the build failed" }
$env:CARGO_ENCODED_RUSTFLAGS = $before
$built = if ($env:CARGO_TARGET_DIR) { "$env:CARGO_TARGET_DIR/$target/release" } else { "$root/target/$target/release" }
$name = "mimicwright-windows-x64"
$folder = "$root/dist/$name"
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
# The same places as in the source, so that the links in README.md and THIRD-PARTY.md work.
foreach ($f in "LICENSE", "README.md", "THIRD-PARTY.md", "media/1-app.png", "crates/app/assets/Figtree-OFL.txt",
    "crates/app/assets/CascadiaMono-OFL.txt", "crates/sight/models/LICENSE-APACHE.txt") {
    New-Item -ItemType Directory -Force (Split-Path "$folder/$f") | Out-Null
    Copy-Item "$root/$f" "$folder/$f"
}
Copy-Item "$root/docs" $folder -Recurse
Copy-Item "$built/mimicwright.exe" $folder
$zip = "$folder.zip"
if (Test-Path $zip) { Remove-Item $zip }
# Compress-Archive writes backslashes into the names, which other systems do not understand.
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C "$root/dist" $name
"$((Get-FileHash $zip).Hash.ToLower())  $name.zip" | Out-File "$root/dist/SHA256SUMS.txt" -Encoding ascii
Get-Item $zip | Select-Object Name, Length
