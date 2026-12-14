#!/usr/bin/env node
"use strict";

// Thin launcher for the prebuilt snapfind binary.
//
// npm installs exactly one of the platform packages listed in
// optionalDependencies (chosen by npm from their "os"/"cpu" fields). This
// script finds that package's binary and runs it with the same arguments.
// It performs no network access and there are no install scripts.

const { spawnSync } = require("node:child_process");

const PACKAGES = {
  "darwin-arm64": "snapfind-darwin-arm64",
  "darwin-x64": "snapfind-darwin-x64",
};

const key = `${process.platform}-${process.arch}`;
const pkg = PACKAGES[key];
if (!pkg) {
  console.error(`snapfind: unsupported platform ${key}. snapfind runs on macOS only.`);
  process.exit(2);
}

let binary;
try {
  binary = require.resolve(`${pkg}/bin/snapfind`);
} catch {
  console.error(
    `snapfind: the "${pkg}" package is missing. ` +
      "Reinstall without --omit=optional / --no-optional."
  );
  process.exit(2);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: "inherit" });
if (result.error) {
  console.error(`snapfind: ${result.error.message}`);
  process.exit(2);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
}
process.exit(result.status ?? 2);
