#!/usr/bin/env node
'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ensureBinary, getTarget } = require('../scripts/postinstall');

async function main() {
  const { binPath } = getTarget();
  if (!fs.existsSync(binPath)) {
    await ensureBinary();
  }
  const result = spawnSync(binPath, process.argv.slice(2), {
    stdio: 'inherit',
    windowsHide: false,
  });
  if (result.error) {
    console.error(`Failed to launch CodeAtlas CLI: ${result.error.message}`);
    process.exit(1);
  }
  process.exit(result.status ?? 1);
}

main().catch((err) => {
  console.error(`CodeAtlas CLI error: ${err.message}`);
  process.exit(1);
});
