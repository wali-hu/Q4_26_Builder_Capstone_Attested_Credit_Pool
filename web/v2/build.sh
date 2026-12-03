#!/usr/bin/env bash
# Builds web/v2/client.bundle.js from web/v2/client.mjs + zk/client + zk/scripts/notecrypt.mjs.
# circomlibjs is aliased to its Poseidon module only: its root index also pulls eddsa/mimc code that
# needs Node streams. buildPoseidon is the same function either way.
set -euo pipefail
cd "$(dirname "$0")/../.."
npx esbuild web/v2/client.mjs --bundle --format=esm --platform=browser --target=es2022 \
  --outfile=web/v2/client.bundle.js --external:node:fs --inject:web/v2/src/shims.mjs \
  --define:global=globalThis --alias:circomlibjs=./node_modules/circomlibjs/src/poseidon_wasm.js \
  --minify --legal-comments=none
