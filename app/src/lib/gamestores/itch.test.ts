// itch.io in Phase 0 (docs/stores-itch-plan.md): GRID knows the store (its
// source, mark, caps and tool) but doesn't show it anywhere yet, in desktop
// or TV mode.
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import type { StoreSource } from '../api';
import { gameKey, parseGameKey, STORE_SOURCES } from '../gameKey';
import { STOREFRONT_ORDER } from '../romm/order';
import { rommStatus } from '../romm/fixtures.test-util';
import { enabledStatuses } from '../stores/gameStores.svelte';
import { welcomeRows as tvWelcomeRows } from '../tv/startup/welcomePage';
import { welcomeRows } from '../welcome';
import { status } from './fixtures.test-util';
import {
  canBackup,
  ENABLED_STORES,
  hasCloud,
  hasDlc,
  hasTool,
  isEnabledStore,
  managedByClient,
  STORE_ORDER,
  storeMark,
  storeName,
  storeOfKey,
  storesLede,
  storeTool,
} from './marks';
import { storeRailGroups } from './rail';

const itchStatus = () =>
  status({ source: 'itch', connection: 'connected', username: 'sam', owned: 'ready', owned_count: 3, in_rail: true });

describe('itch.io in Phase 0', () => {
  it('is a known store source', () => {
    expect(STORE_SOURCES).toContain('itch');
    expect(STORE_ORDER).toContain('itch');
    expect(STOREFRONT_ORDER).toContain('itch');
    expect(parseGameKey('itch:48')).toEqual({ source: 'itch', storeId: '48' });
    expect(gameKey({ source: 'itch', store_id: '48', rom_id: null })).toBe('itch:48');
    expect(storeOfKey('itch:48')).toBe('itch');
  });

  it('has its mark, tool and v1 caps', () => {
    expect(storeName('itch')).toBe('itch.io');
    expect(storeMark('itch').mono).toBe('i');
    expect(storeTool('itch')).toEqual({ name: 'butler', pkg: 'butler' });
    expect(hasTool('itch')).toBe(true);
    expect(hasCloud('itch')).toBe(false);
    expect(canBackup('itch')).toBe(false);
    expect(hasDlc('itch')).toBe(false);
    expect(managedByClient('itch')).toBe(false);
  });

  it('is not enabled', () => {
    expect(ENABLED_STORES).not.toContain('itch');
    expect(isEnabledStore('itch')).toBe(false);
  });

  it('shows in no store list, even with a connected status', () => {
    const statuses = [itchStatus()];
    expect(enabledStatuses(statuses)).toEqual([]);
    expect(storeRailGroups(statuses).map((g) => g.source)).not.toContain('itch');
    expect(welcomeRows(rommStatus(), statuses).map((r) => r.id)).not.toContain('itch');
    const tv = tvWelcomeRows(rommStatus(), (s: StoreSource) => (s === 'itch' ? itchStatus() : null), false);
    expect(tv.map((r) => r.id)).toEqual(['amazon', 'epic', 'gog', 'romm', 'steam']);
    expect(storesLede()).not.toContain('itch');
  });
});
