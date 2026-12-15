#!/usr/bin/env bash
# Reproducible build of the Dabao firmware with the `shrincs` console command.
#   bash setup.sh
# Fetches xous-core at a pinned commit, applies shrincs.patch, installs the Xous Rust toolkit
# if needed, and builds loader.uf2, xous.uf2 and apps.uf2.
set -euo pipefail
cd "$(dirname "$0")"
REV=96ea02190b47568068e36793f96078f8274b035a   # xous-core commit the patch applies to

# macOS only: some Xcode/CommandLineTools combinations fail to link host tools against the
# newest SDK ("tapi error: malformed file"). Point SDKROOT at an older SDK if one exists.
if [ "$(uname)" = "Darwin" ] && [ -z "${SDKROOT:-}" ]; then
  for sdk in /Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk /Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk; do
    if [ -d "$sdk" ]; then export SDKROOT="$sdk"; break; fi
  done
fi

if [ ! -d xous-core ]; then
  git clone --filter=blob:none https://github.com/betrusted-io/xous-core
fi
cd xous-core
git checkout -q "$REV"
if git apply --reverse --check ../shrincs.patch 2>/dev/null; then
  echo "shrincs.patch already applied"
else
  git apply ../shrincs.patch
fi
rustup target add riscv32imac-unknown-none-elf
cargo xtask install-toolkit
cargo xtask dabao dabao-console
echo
echo "Build finished. Copy all three UF2 files to the BAOCHIP drive (hold PROG while plugging in):"
ls -l target/riscv32imac-unknown-xous-elf/release/{loader,xous,apps}.uf2
