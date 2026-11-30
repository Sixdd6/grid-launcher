#!/usr/bin/env node
/**
 * Seeds the `romm-collections` and `tv-romm-collections` stage groups
 * (RommStorefront README § RomM › Platforms and Collections) once, before
 * the first spec: a fresh profile (the welcome asks for RomM) with a library
 * folder and one installed RomM game, Super Mario World (rom 101 on the
 * mock, Super Nintendo), so a collection holding it shows Play and the
 * Platforms overview counts it installed. The collections come from the
 * shared fixtures' `collections.json`.
 *
 * Both systems are set to None, so nothing installs an emulator (and their
 * Platforms tiles say "No default emulator").
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';

import { tomlString, writeRegistry } from './registry-schema.mjs';

const dataDir = process.argv[2];
if (!dataDir) {
  console.error('usage: romm-collections-seed.mjs <data-dir>');
  process.exit(1);
}

const library = path.join(dataDir, 'library');
mkdirSync(library, { recursive: true });
writeFileSync(
  path.join(dataDir, 'config.toml'),
  `schema_version = 1
library_path = ${tomlString(library)}
library_layout_version = 2

[default_emulators]
"Super Nintendo Entertainment System" = "<none>"
Arcade = "<none>"
`,
);

const sql = (value) => `'${String(value).replace(/'/g, "''")}'`;
const now = Math.floor(Date.now() / 1000);
const PLATFORM = 'Super Nintendo Entertainment System';
const TITLE = 'Super Mario World';
const dir = path.join(library, 'games', PLATFORM, TITLE);
const file = path.join(dir, `${TITLE}.sfc`);
mkdirSync(dir, { recursive: true });
writeFileSync(file, Buffer.alloc(2048, 0x40));
writeRegistry(
  path.join(dataDir, 'grid-launcher.db'),
  `
INSERT INTO installed_games
  (title, platform, title_key, platform_key, platform_slug, rom_id, rom_file_name,
   extracted_path, filesize_bytes, installed_at, last_played_at, images_version, source_server)
VALUES
  (${sql(TITLE)}, ${sql(PLATFORM)}, ${sql(TITLE.toLowerCase())}, ${sql(PLATFORM.toLowerCase())}, 'snes',
   101, ${sql(path.basename(file))}, ${sql(file)}, 2048, ${now - 100}, 0, 1, '');
`,
);
