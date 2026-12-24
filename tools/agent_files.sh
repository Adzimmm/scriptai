#!/bin/zsh
# The Agent's folder for a build, `adzim`, in the form AI Suite knows (SUITE-FORMAT.md in PremiereAI's repo):
#   tools/agent_files.sh <where the folder goes>
set -e
cd ${0:A:h:h}
TO=$1/adzim; BRAIN=../adzim-agent/brain
rm -rf "$TO"; mkdir -p "$TO"
rsync -a --exclude tests --exclude __pycache__ --exclude .DS_Store $BRAIN/ "$TO/"
cp tools/agent/SCRIPTAI.md "$TO/"
cp tools/brand/ScriptAI.iconset/icon_256x256.png "$TO/icon.png"
cp tools/brand/ScriptAI.ico "$TO/icon.ico"
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
printf '{"version": "%s", "commit": "%s", "built": "%s", "app_name": "ScriptAI", "port": 0, "engine": "ScriptAI.exe"}\n' \
  $VERSION $(git rev-parse HEAD) $(date -u +%Y-%m-%dT%H:%M:%SZ) > "$TO/build.json"
