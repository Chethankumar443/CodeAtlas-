'use strict';

const crypto = require('node:crypto');
const fs = require('node:fs');
const https = require('node:https');
const path = require('node:path');

const pkg = require('../package.json');
const REPO_HOST = 'github.com';
const REPO_SLUG = 'Chethankumar443/CodeAtlas-';
const TAG = `v${pkg.version}`;

function getTarget() {
  const platform = process.platform;
  const arch = process.arch;

  let asset;
  let localName = 'codeatlas';

  if (platform === 'win32' && arch === 'x64') {
    asset = 'codeatlas-cli-windows-x64.exe';
    localName = 'codeatlas.exe';
  } else if (platform === 'darwin' && arch === 'arm64') {
    asset = 'codeatlas-cli-macos-arm64';
  } else if (platform === 'darwin' && arch === 'x64') {
    asset = 'codeatlas-cli-macos-x64';
  } else if (platform === 'linux' && arch === 'x64') {
    asset = 'codeatlas-cli-linux-x64';
  } else {
    throw new Error(`Unsupported platform/arch: ${platform}/${arch}`);
  }

  const binDir = path.join(__dirname, '..', '.bin-cache');
  const binPath = path.join(binDir, localName);
  const baseUrl = ['https:', '', REPO_HOST, REPO_SLUG, 'releases', 'download', TAG].join('/');
  return { asset, binDir, binPath, baseUrl };
}

function downloadBuffer(url, redirects = 0) {
  return new Promise((resolve, reject) => {
    if (redirects > 5) return reject(new Error('Too many redirects'));
    https
      .get(url, { headers: { 'User-Agent': `codeatlas-npm/${pkg.version}` } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
          res.resume();
          return resolve(downloadBuffer(res.headers.location, redirects + 1));
        }
        if (res.statusCode !== 200) {
          res.resume();
          return reject(new Error(`HTTP ${res.statusCode} fetching ${url}`));
        }
        const chunks = [];
        res.on('data', (c) => chunks.push(c));
        res.on('end', () => resolve(Buffer.concat(chunks)));
        res.on('error', reject);
      })
      .on('error', reject);
  });
}

function parseExpectedHash(sumsText, assetName) {
  for (const line of sumsText.split(/\r?\n/)) {
    const parts = line.trim().split(/\s+/);
    if (parts.length >= 2 && parts[parts.length - 1] === assetName) {
      return parts[0].toLowerCase();
    }
  }
  return null;
}

async function ensureBinary() {
  const { asset, binDir, binPath, baseUrl } = getTarget();
  fs.mkdirSync(binDir, { recursive: true });

  const assetUrl = `${baseUrl}/${asset}`;
  const sumsUrl = `${baseUrl}/SHA256SUMS.txt`;

  process.stdout.write(`Downloading ${asset} (${TAG})...\n`);
  const data = await downloadBuffer(assetUrl);

  try {
    const sumsBuf = await downloadBuffer(sumsUrl);
    const expected = parseExpectedHash(sumsBuf.toString('utf8'), asset);
    if (expected) {
      const actual = crypto.createHash('sha256').update(data).digest('hex');
      if (actual !== expected) {
        throw new Error(`SHA-256 mismatch for ${asset} (expected ${expected}, got ${actual})`);
      }
    }
  } catch (err) {
    if (String(err.message).includes('SHA-256 mismatch')) throw err;
  }

  fs.writeFileSync(binPath, data);
  if (process.platform !== 'win32') {
    fs.chmodSync(binPath, 0o755);
  }
  process.stdout.write(`Installed CodeAtlas CLI (${TAG}) to ${binPath}\n`);
}

if (require.main === module) {
  ensureBinary().catch((err) => {
    console.warn(`CodeAtlas postinstall warning: ${err.message}`);
    console.warn('The binary will be downloaded automatically on first run of `codeatlas`.');
  });
}

module.exports = { ensureBinary, getTarget };
