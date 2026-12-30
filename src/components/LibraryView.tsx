import React, { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  Download,
  FolderOpen,
  Gamepad2,
  ImageDown,
  Play,
  Plus,
  PlusSquare,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { resolveArtworkUrl } from "../lib/tauri";
import type { MmapStatus, RecompManifest } from "../types";

interface LibraryViewProps {
  games: RecompManifest[];
  focusedIndex: number;
  onFocusIndex: (idx: number) => void;
  mmapStatus: MmapStatus | null;
  showAdvanced: boolean;
  fetchingArtworkId: string | null;
  onLaunch: (game: RecompManifest) => void;
  onUpdateRecomp: (game: RecompManifest) => void;
  onInjectSteam: (game: RecompManifest) => void;
  onFetchArtwork: (game: RecompManifest) => void;
  onImportManifest: () => void;
  onAddStandalone: (manifest: RecompManifest) => Promise<void>;
  onRemoveManifest: (id: string) => Promise<void>;
  onPickBinary: () => Promise<string | null>;
  onGoToPorts: () => void;
  onGoToLinuxSettings: () => void;
}

export const LibraryView: React.FC<LibraryViewProps> = ({
  games,
  focusedIndex,
  onFocusIndex,
  mmapStatus,
  showAdvanced,
  fetchingArtworkId,
  onLaunch,
  onUpdateRecomp,
  onInjectSteam,
  onFetchArtwork,
  onImportManifest,
  onAddStandalone,
  onRemoveManifest,
  onPickBinary,
  onGoToPorts,
  onGoToLinuxSettings,
}) => {
  const [showAddModal, setShowAddModal] = useState(false);
  const [contextMenu, setContextMenu] = useState<{
    game: RecompManifest;
    x: number;
    y: number;
  } | null>(null);
  const [name, setName] = useState("");
  const [platform, setPlatform] = useState("N64");
  const [binaryPath, setBinaryPath] = useState("");
  const [launchArgs, setLaunchArgs] = useState("");
  const [requiresMmap, setRequiresMmap] = useState(false);
  const cardRefs = useRef<Array<HTMLButtonElement | null>>([]);

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("click", close);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("resize", close);
    };
  }, [contextMenu]);

  const openContextMenu = (
    e: React.MouseEvent,
    game: RecompManifest,
    idx: number
  ) => {
    e.preventDefault();
    onFocusIndex(idx);
    const menuWidth = 220;
    const menuHeight = 230;
    const x = Math.min(e.clientX, window.innerWidth - menuWidth - 12);
    const y = Math.min(e.clientY, window.innerHeight - menuHeight - 12);
    setContextMenu({
      game,
      x: Math.max(8, x),
      y: Math.max(8, y),
    });
  };

  const selectedGame = games[focusedIndex] ?? games[0] ?? null;

  useEffect(() => {
    const el = cardRefs.current[focusedIndex];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "nearest", inline: "center" });
    }
  }, [focusedIndex]);

  const handleSaveNew = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || !binaryPath.trim()) return;
    const id = name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/(^-|-$)/g, "");
    const manifest: RecompManifest = {
      schema_version: 1,
      id: id || `recomp-${Date.now()}`,
      name: name.trim(),
      game_title: `${platform} Recompilation`,
      platform,
      version: "1.0.0",
      description: `Standalone ${platform} static recompilation.`,
      mode: "standalone",
      requires_mmap_min_addr_zero: requiresMmap,
      tags: [platform, "Standalone"],
      standalone: {
        binary_path: binaryPath.trim(),
        working_dir: null,
        launch_args: launchArgs
          .split(/\s+/)
          .map((s) => s.trim())
          .filter(Boolean),
        env: {},
        build_args: [],
      },
    };
    await onAddStandalone(manifest);
    setName("");
    setBinaryPath("");
    setLaunchArgs("");
    setRequiresMmap(false);
    setShowAddModal(false);
  };

  return (
    <div className="flex h-full flex-col gap-5 overflow-hidden">
      {/* Selected Game Detail Panel */}
      {selectedGame ? (
        <section className="rounded-xl border border-neutral-200 bg-white p-6 dark:border-neutral-800 dark:bg-[#16181d]">
          <div className="flex flex-col justify-between gap-5 lg:flex-row lg:items-center">
            <div className="min-w-0 max-w-2xl space-y-2">
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <span className="rounded bg-neutral-100 px-2 py-0.5 font-semibold text-neutral-700 dark:bg-neutral-800 dark:text-neutral-300">
                  {selectedGame.platform}
                </span>
                {selectedGame.game_title && (
                  <span className="text-neutral-500 dark:text-neutral-400">
                    {selectedGame.game_title}
                  </span>
                )}
                <span className="text-neutral-400 dark:text-neutral-600">·</span>
                <span className="font-mono text-neutral-500 dark:text-neutral-400">
                  v{selectedGame.version}
                </span>
              </div>

              <h1 className="text-2xl font-semibold tracking-tight text-neutral-900 dark:text-neutral-50">
                {selectedGame.name}
              </h1>
              <p className="text-sm leading-relaxed text-neutral-600 dark:text-neutral-400">
                {selectedGame.description}
              </p>

              {showAdvanced && selectedGame.standalone && (
                <div className="truncate rounded-md border border-neutral-200 bg-neutral-50 px-2.5 py-1.5 font-mono text-xs text-neutral-600 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-400">
                  {selectedGame.standalone.binary_path}
                </div>
              )}

              {selectedGame.requires_mmap_min_addr_zero &&
                mmapStatus &&
                !mmapStatus.is_zero && (
                  <div className="flex items-center justify-between gap-3 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-900/70 dark:bg-amber-950/40 dark:text-amber-200">
                    <span className="inline-flex items-center gap-2">
                      <AlertCircle className="h-4 w-4 shrink-0 text-amber-600 dark:text-amber-400" />
                      This title requires low-address memory mapping (vm.mmap_min_addr = 0).
                    </span>
                    <button
                      type="button"
                      onClick={onGoToLinuxSettings}
                      className="shrink-0 font-semibold underline underline-offset-2 hover:text-amber-700 dark:hover:text-amber-100"
                    >
                      Configure in Settings
                    </button>
                  </div>
                )}
            </div>

            <div className="flex shrink-0 flex-wrap items-center gap-2.5">
              <button
                type="button"
                onClick={() => onLaunch(selectedGame)}
                className="inline-flex items-center gap-2 rounded-lg bg-blue-600 px-5 py-2.5 text-sm font-medium text-white transition hover:bg-blue-700 active:bg-blue-800"
              >
                <Play className="h-4 w-4 fill-current" />
                Launch
              </button>

              <button
                type="button"
                onClick={() => onInjectSteam(selectedGame)}
                className="inline-flex items-center gap-2 rounded-lg border border-neutral-300 bg-white px-4 py-2.5 text-sm font-medium text-neutral-800 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-100 dark:hover:bg-neutral-700"
              >
                <PlusSquare className="h-4 w-4" />
                Add to Steam
              </button>

              <button
                type="button"
                disabled={fetchingArtworkId === selectedGame.id}
                onClick={() => onFetchArtwork(selectedGame)}
                title="Fetch cover, hero, and logo from SteamGridDB and sync to Steam Grid"
                className="inline-flex items-center gap-2 rounded-lg border border-neutral-300 bg-white px-3.5 py-2.5 text-sm font-medium text-neutral-700 transition hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
              >
                <ImageDown className="h-4 w-4" />
                {fetchingArtworkId === selectedGame.id ? "Fetching..." : "Artwork"}
              </button>

              <button
                type="button"
                onClick={() => onRemoveManifest(selectedGame.id)}
                title="Remove from library"
                className="inline-flex items-center justify-center rounded-lg border border-neutral-200 p-2.5 text-neutral-500 transition hover:border-red-300 hover:bg-red-50 hover:text-red-600 dark:border-neutral-800 dark:text-neutral-400 dark:hover:border-red-900 dark:hover:bg-red-950/40 dark:hover:text-red-400"
              >
                <Trash2 className="h-4 w-4" />
              </button>
            </div>
          </div>
        </section>
      ) : (
        <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-neutral-300 bg-white p-10 text-center dark:border-neutral-800 dark:bg-[#16181d]">
          <Gamepad2 className="mb-2.5 h-8 w-8 text-neutral-400" />
          <h2 className="text-base font-semibold text-neutral-900 dark:text-neutral-100">
            No games installed yet
          </h2>
          <p className="mt-1 max-w-md text-sm text-neutral-500 dark:text-neutral-400">
            Install a playable port from the Ports tab, compile a title with a CLI recompiler, or import an existing <code className="font-mono text-xs">recomplauncher.json</code>.
          </p>
          <div className="mt-4 flex flex-wrap items-center justify-center gap-2">
            <button
              type="button"
              onClick={onGoToPorts}
              className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-4 py-2 text-xs font-medium text-white transition hover:bg-blue-700"
            >
              <Download className="h-3.5 w-3.5" />
              Browse Playable Ports
            </button>
            <button
              type="button"
              onClick={onImportManifest}
              className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3.5 py-2 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              Import Manifest
            </button>
          </div>
        </div>
      )}

      {/* Library Bar */}
      <div className="flex items-center justify-between">
        <div className="flex items-baseline gap-2">
          <h2 className="text-sm font-semibold text-neutral-900 dark:text-neutral-100">
            Installed Recomps
          </h2>
          <span className="text-xs text-neutral-500 dark:text-neutral-400">
            {games.length} {games.length === 1 ? "title" : "titles"}
          </span>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onImportManifest}
            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-[#16181d] dark:text-neutral-200 dark:hover:bg-neutral-800"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            Import Manifest
          </button>
          <button
            type="button"
            onClick={() => setShowAddModal(true)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-neutral-900 px-3 py-1.5 text-xs font-medium text-white transition hover:bg-neutral-800 dark:bg-neutral-100 dark:text-neutral-900 dark:hover:bg-neutral-200"
          >
            <Plus className="h-3.5 w-3.5" />
            Add Game
          </button>
        </div>
      </div>

      {/* Flat Game Card Grid */}
      <div className="bp-scroll -m-1.5 grid flex-1 grid-cols-1 content-start gap-3.5 overflow-y-auto p-1.5 sm:grid-cols-2 lg:grid-cols-3">
        {games.map((game, idx) => {
          const isFocused = idx === focusedIndex;
          const coverSrc = resolveArtworkUrl(game.cover_art);
          return (
            <button
              key={game.id}
              ref={(el) => {
                cardRefs.current[idx] = el;
              }}
              type="button"
              onClick={() => onFocusIndex(idx)}
              onDoubleClick={() => onLaunch(game)}
              onContextMenu={(e) => openContextMenu(e, game, idx)}
              className={`flex flex-col justify-between rounded-xl border p-4 text-left transition ${
                isFocused
                  ? "bp-focus border-blue-600 bg-white dark:border-blue-500 dark:bg-[#1b1e24]"
                  : "border-neutral-200 bg-white hover:border-neutral-300 dark:border-neutral-800 dark:bg-[#16181d] dark:hover:border-neutral-700"
              }`}
            >
              <div>
                <div className="mb-3 flex items-center justify-between gap-2">
                  <span className="rounded bg-neutral-100 px-2 py-0.5 text-[11px] font-semibold text-neutral-700 dark:bg-neutral-800 dark:text-neutral-300">
                    {game.platform}
                  </span>
                  <span className="font-mono text-[11px] text-neutral-400 dark:text-neutral-500">
                    v{game.version}
                  </span>
                </div>

                <div className="flex items-start gap-3">
                  {coverSrc && (
                    <img
                      src={coverSrc}
                      alt={game.name}
                      className="h-16 w-12 shrink-0 rounded-md border border-neutral-200 object-cover dark:border-neutral-700"
                    />
                  )}
                  <div className="min-w-0">
                    <h3 className="text-base font-semibold text-neutral-900 dark:text-neutral-100">
                      {game.name}
                    </h3>
                    {game.game_title && (
                      <p className="mt-0.5 text-xs text-neutral-500 dark:text-neutral-400">
                        {game.game_title}
                      </p>
                    )}
                  </div>
                </div>
                <p className="mt-2 line-clamp-2 text-xs leading-relaxed text-neutral-600 dark:text-neutral-400">
                  {game.description}
                </p>
              </div>

              <div className="mt-4 flex items-center justify-between border-t border-neutral-100 pt-3 text-xs dark:border-neutral-800/80">
                <span className="text-neutral-500 dark:text-neutral-400">
                  {game.author || "Standalone"}
                </span>
                {isFocused && (
                  <span className="font-medium text-blue-600 dark:text-blue-400">
                    Selected
                  </span>
                )}
              </div>
            </button>
          );
        })}
      </div>

      {/* Right-Click Context Menu */}
      {contextMenu && (
        <div
          role="menu"
          onClick={(e) => e.stopPropagation()}
          style={{ left: contextMenu.x, top: contextMenu.y }}
          className="fixed z-50 w-52 overflow-hidden rounded-xl border border-neutral-200 bg-white p-1.5 shadow-xl dark:border-neutral-700 dark:bg-[#1a1d23]"
        >
          <div className="truncate px-2.5 py-1.5 text-[11px] font-semibold text-neutral-500 dark:text-neutral-400">
            {contextMenu.game.name}
          </div>
          <div className="my-1 border-t border-neutral-100 dark:border-neutral-800" />
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const g = contextMenu.game;
              setContextMenu(null);
              onLaunch(g);
            }}
            className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-neutral-800 transition hover:bg-neutral-100 dark:text-neutral-100 dark:hover:bg-neutral-800"
          >
            <Play className="h-3.5 w-3.5 text-blue-600 dark:text-blue-400" />
            Launch
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const g = contextMenu.game;
              setContextMenu(null);
              onUpdateRecomp(g);
            }}
            className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-neutral-800 transition hover:bg-neutral-100 dark:text-neutral-100 dark:hover:bg-neutral-800"
          >
            <RefreshCw className="h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400" />
            Update (In Place)
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const g = contextMenu.game;
              setContextMenu(null);
              onInjectSteam(g);
            }}
            className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-neutral-800 transition hover:bg-neutral-100 dark:text-neutral-100 dark:hover:bg-neutral-800"
          >
            <PlusSquare className="h-3.5 w-3.5 text-neutral-500 dark:text-neutral-400" />
            Add to Steam
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const g = contextMenu.game;
              setContextMenu(null);
              onFetchArtwork(g);
            }}
            className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-neutral-800 transition hover:bg-neutral-100 dark:text-neutral-100 dark:hover:bg-neutral-800"
          >
            <ImageDown className="h-3.5 w-3.5 text-neutral-500 dark:text-neutral-400" />
            Fetch Artwork
          </button>
          <div className="my-1 border-t border-neutral-100 dark:border-neutral-800" />
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const g = contextMenu.game;
              setContextMenu(null);
              onRemoveManifest(g.id);
            }}
            className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-red-600 transition hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950/40"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Remove from Library
          </button>
        </div>
      )}

      {/* Add Standalone Modal */}
      {showAddModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleSaveNew}
            className="w-full max-w-md rounded-xl border border-neutral-200 bg-white p-6 shadow-xl dark:border-neutral-800 dark:bg-[#16181d]"
          >
            <div className="mb-4 flex items-center justify-between">
              <h3 className="text-base font-semibold text-neutral-900 dark:text-neutral-100">
                Add Standalone Game
              </h3>
              <button
                type="button"
                onClick={() => setShowAddModal(false)}
                className="rounded-md p-1 text-neutral-500 hover:bg-neutral-100 hover:text-neutral-900 dark:hover:bg-neutral-800 dark:hover:text-neutral-100"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="space-y-4">
              <div>
                <label
                  htmlFor="add-game-name"
                  className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                >
                  Title
                </label>
                <input
                  id="add-game-name"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  required
                  placeholder="e.g. Zelda 64: Recompiled"
                  className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 text-sm text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                />
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label
                    htmlFor="add-game-platform"
                    className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    Console
                  </label>
                  <select
                    id="add-game-platform"
                    value={platform}
                    onChange={(e) => setPlatform(e.target.value)}
                    className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 text-sm text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  >
                    <option value="Switch">Switch</option>
                    <option value="PSP">PSP</option>
                    <option value="PS1">PS1</option>
                    <option value="PS2">PS2</option>
                    <option value="PS3">PS3</option>
                    <option value="PS4">PS4</option>
                    <option value="N64">N64</option>
                    <option value="GameCube">GameCube / Wii</option>
                    <option value="Xbox 360">Xbox 360</option>
                  </select>
                </div>
                <div>
                  <label
                    htmlFor="add-game-args"
                    className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    Launch arguments
                  </label>
                  <input
                    id="add-game-args"
                    value={launchArgs}
                    onChange={(e) => setLaunchArgs(e.target.value)}
                    placeholder="Optional"
                    className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 text-sm text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  />
                </div>
              </div>

              <div>
                <label
                  htmlFor="add-game-bin"
                  className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                >
                  Executable or AppImage
                </label>
                <div className="flex gap-2">
                  <input
                    id="add-game-bin"
                    value={binaryPath}
                    onChange={(e) => setBinaryPath(e.target.value)}
                    required
                    placeholder="/home/deck/recomps/game/game_recomp"
                    className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  />
                  <button
                    type="button"
                    onClick={async () => {
                      const picked = await onPickBinary();
                      if (picked) setBinaryPath(picked);
                    }}
                    className="rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                  >
                    Browse
                  </button>
                </div>
              </div>

              <label className="flex items-center gap-2 text-xs text-neutral-700 dark:text-neutral-300">
                <input
                  type="checkbox"
                  checked={requiresMmap}
                  onChange={(e) => setRequiresMmap(e.target.checked)}
                  className="h-4 w-4 rounded border-neutral-300 accent-blue-600"
                />
                Requires low-address memory mapping (vm.mmap_min_addr = 0)
              </label>
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowAddModal(false)}
                className="rounded-lg border border-neutral-300 px-4 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:text-neutral-300 dark:hover:bg-neutral-800"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="rounded-lg bg-blue-600 px-4 py-2 text-xs font-medium text-white hover:bg-blue-700"
              >
                Add to Library
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
};
