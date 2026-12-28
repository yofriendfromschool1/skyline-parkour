# Fetches what building with NVIDIA DLSS needs into vendor_sdk/, which git ignores, and
# switches DLSS on for this computer. Nothing is installed; delete vendor_sdk/ to undo it.
#
#   powershell -ExecutionPolicy Bypass -File scripts\get-dlss.ps1
#
# NVIDIA's SDK comes under NVIDIA's own licence: by using it you accept
# vendor_sdk\dlss\LICENSE.txt. It and its DLLs must not be put into this repository.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$sdk = Join-Path $root 'vendor_sdk'
New-Item -ItemType Directory -Force $sdk, "$sdk\vulkan", "$sdk\llvm" | Out-Null

# The version that Bevy's `dlss_wgpu` 6.0 is made for.
if (-not (Test-Path "$sdk\dlss\include\nvsdk_ngx.h")) {
    git clone --depth 1 --branch v310.9.1 https://github.com/NVIDIA/DLSS "$sdk\dlss"
}
# The build only reads the headers of the Vulkan SDK.
if (-not (Test-Path "$sdk\vulkan\headers\include\vulkan\vulkan.h")) {
    git clone --depth 1 https://github.com/KhronosGroup/Vulkan-Headers "$sdk\vulkan\headers"
}
# libclang reads NVIDIA's headers. It comes as one small package.
if (-not (Get-ChildItem "$sdk\llvm" -Recurse -Filter libclang.dll -ErrorAction SilentlyContinue)) {
    $zip = "$sdk\llvm\libclang.zip"
    $url = (Invoke-RestMethod 'https://pypi.org/pypi/libclang/json').urls | Where-Object filename -like '*win_amd64.whl' | Select-Object -First 1
    Invoke-WebRequest $url.url -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $url.digests.sha256) { throw 'libclang: the download is damaged' }
    Expand-Archive $zip "$sdk\llvm" -Force
    Remove-Item $zip
}
$clang = (Get-ChildItem "$sdk\llvm" -Recurse -Filter libclang.dll | Select-Object -First 1).DirectoryName.Substring($root.Length + 1).Replace('\', '/')

@"
# Written by scripts/get-dlss.ps1. Delete this file to build without DLSS.
[env]
DLSS_SDK = { value = "vendor_sdk/dlss", relative = true }
VULKAN_SDK = { value = "vendor_sdk/vulkan/headers", relative = true }
LIBCLANG_PATH = { value = "$clang", relative = true }

[target.x86_64-pc-windows-msvc]
rustflags = ["--cfg", "dlss_sdk"]
"@ | Set-Content -Encoding ascii "$sdk\config.toml"
'DLSS is on. Build as always: cargo run --release -p client'
