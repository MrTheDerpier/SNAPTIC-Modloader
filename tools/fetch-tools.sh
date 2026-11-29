# Bundled binaries are NOT committed — run this once to populate tools/bin/
# (gore + GDRE Tools are only needed for the decompile feature; gdpatch_loader.dll
#  is only needed to launch the game modded)

set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p tools/bin

echo "== gore (PCK extraction + key recovery) =="
curl -sL -o /tmp/snaptic_gore.tar.gz \
  https://github.com/figurophobia/gore/releases/latest/download/linux-x86_64.tar.gz
tar -xzf /tmp/snaptic_gore.tar.gz -C tools/bin gore
chmod +x tools/bin/gore

echo "== GDRE Tools (project recovery backend) =="
tools/bin/gore setup   # installs GDRE to ~/.local/share/gore
cp ~/.local/share/gore/gdre_tools.x86_64 \
   ~/.local/share/gore/gdre_tools.pck \
   ~/.local/share/gore/libGodotMonoDecompNativeAOT.so \
   tools/bin/

echo "== GDPatch loader (winmm.dll source) =="
curl -sL -o tools/bin/gdpatch_loader.dll \
  https://github.com/GDPatch/GDPatch/releases/latest/download/gdpatch_loader.dll

echo "== tools ready =="
ls -la tools/bin
