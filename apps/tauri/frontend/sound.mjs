/**
 * @file sound.mjs
 * Browser ES module for handling sound effects and background music.
 * No DOM globals are touched at import time; fully testable in Node by injecting a fake audio factory.
 */

/**
 * Maximum number of simultaneous sound effect channels.
 * @type {number}
 */
export const SE_CHANNELS = 10;

/**
 * Constructs the URL for a sound asset.
 * @param {string} assetBaseUrl - The base URL for assets.
 * @param {string} file - The filename of the sound asset.
 * @returns {string} The full URL to the sound asset.
 */
export function soundUrl(assetBaseUrl, file) {
  return `${assetBaseUrl}/sound/${encodeURIComponent(file)}`;
}

/**
 * Checks if a file is a MIDI file based on its extension.
 * @param {string} file - The filename to check.
 * @returns {boolean} True if the file has a .mid or .midi extension (case-insensitive).
 */
export function isMidi(file) {
  const lower = file.toLowerCase();
  return lower.endsWith('.mid') || lower.endsWith('.midi');
}

/**
 * Creates a sound player instance that handles play/stop commands for SE and BGM.
 * @param {Object} [options] - Configuration options.
 * @param {(url: string) => Object} [options.createAudio] - Factory function to create audio elements. Defaults to using `new Audio(url)`.
 * @param {() => string} [options.getAssetBaseUrl] - Function that returns the base URL for assets. Defaults to `"http://emuera.localhost"`.
 * @param {(message: string) => void} [options.onLog] - Callback for logging messages. Defaults to a no-op.
 * @returns {{ handle: (cmd: any) => void, stopAll: () => void, state: { seVolume: number, bgmVolume: number, playing: number, bgmFile: string|null } }} The sound player API.
 */
export function createSoundPlayer({
  createAudio = (url) => new Audio(url),
  getAssetBaseUrl = () => "http://emuera.localhost",
  onLog = () => {}
} = {}) {
  let seVolume = 100;
  let bgmVolume = 100;
  /** @type {Array<{ audio: Object, playsRemaining: number }>} */
  const activeSEs = [];
  /** @type {{ audio: Object, file: string } | null} */
  let currentBgm = null;

  /**
   * Releases (stops and removes) a specific sound effect entry.
   * @param {Object} entry - The SE entry to release.
   */
  function releaseSE(entry) {
    const idx = activeSEs.indexOf(entry);
    if (idx !== -1) {
      activeSEs.splice(idx, 1);
    }
    try {
      entry.audio.pause();
    } catch (e) {
      // Ignore errors during pause
    }
  }

  /**
   * Releases all currently playing sound effects.
   */
  function stopAllSE() {
    const entries = [...activeSEs];
    for (const entry of entries) {
      releaseSE(entry);
    }
  }

  /**
   * Stops and releases the current background music.
   */
  function stopBgmInternal() {
    if (currentBgm) {
      try {
        currentBgm.audio.pause();
      } catch (e) {
        // Ignore errors during pause
      }
      currentBgm = null;
    }
  }

  /**
   * Handles a sound command object.
   * @param {any} cmd - The command to handle, following the Rust enum serde format.
   */
  function handle(cmd) {
    // Handle unit variants (plain strings)
    if (typeof cmd === 'string') {
      if (cmd === "StopSound") {
        stopAllSE();
      } else if (cmd === "StopBgm") {
        stopBgmInternal();
      }
      return;
    }

    if (!cmd || typeof cmd !== 'object') {
      return;
    }

    // Handle struct variants
    if ('PlaySound' in cmd) {
      const { file, count } = cmd.PlaySound;
      playSound(file, count);
    } else if ('PlayBgm' in cmd) {
      const { file } = cmd.PlayBgm;
      playBgm(file);
    } else if ('SoundVolume' in cmd) {
      setSeVolume(cmd.SoundVolume);
    } else if ('BgmVolume' in cmd) {
      setBgmVolume(cmd.BgmVolume);
    }
  }

  /**
   * Plays a sound effect.
   * @param {string} file - The filename of the sound effect.
   * @param {number} count - Number of times to play the sound. Values < 1 are treated as 1.
   */
  function playSound(file, count) {
    if (!file || typeof file !== 'string' || file.trim() === '') {
      return;
    }

    if (isMidi(file)) {
      onLog(`MIDI is not supported: ${file}`);
      return;
    }

    const plays = Math.max(1, count | 0); // Ensure integer >= 1
    const url = soundUrl(getAssetBaseUrl(), file);

    let audio;
    try {
      audio = createAudio(url);
    } catch (e) {
      onLog(`Failed to create audio for ${file}: ${e.message || e}`);
      return;
    }

    // If we are at capacity, drop the oldest one
    if (activeSEs.length >= SE_CHANNELS) {
      const oldest = activeSEs.shift();
      releaseSE(oldest);
    }

    const entry = { audio, playsRemaining: plays };
    activeSEs.push(entry);

    // Set up event listeners using addEventListener only
    audio.addEventListener('ended', () => {
      if (entry.playsRemaining > 1) {
        entry.playsRemaining--;
        try {
          audio.currentTime = 0;
          const playPromise = audio.play();
          if (playPromise && typeof playPromise.catch === 'function') {
            playPromise.catch((err) => {
              onLog(`Play error for ${file}: ${err.message || err}`);
              releaseSE(entry);
            });
          }
        } catch (e) {
          onLog(`Play error for ${file}: ${e.message || e}`);
          releaseSE(entry);
        }
      } else {
        // Finished all plays, free the channel
        releaseSE(entry);
      }
    });

    audio.addEventListener('error', () => {
      onLog(`Audio error for ${file}`);
      releaseSE(entry);
    });

    // Apply current volume
    audio.volume = seVolume / 100;
    audio.loop = false;

    try {
      const playPromise = audio.play();
      if (playPromise && typeof playPromise.catch === 'function') {
        playPromise.catch((err) => {
          onLog(`Play error for ${file}: ${err.message || err}`);
          releaseSE(entry);
        });
      }
    } catch (e) {
      onLog(`Play error for ${file}: ${e.message || e}`);
      releaseSE(entry);
    }
  }

  /**
   * Plays background music.
   * @param {string} file - The filename of the BGM track.
   */
  function playBgm(file) {
    if (!file || typeof file !== 'string' || file.trim() === '') {
      return;
    }

    // If same file is already playing, keep it running (do not restart)
    if (currentBgm && currentBgm.file === file) {
      return;
    }

    if (isMidi(file)) {
      onLog(`MIDI is not supported: ${file}`);
      return;
    }

    // Stop previous BGM
    stopBgmInternal();

    const url = soundUrl(getAssetBaseUrl(), file);

    let audio;
    try {
      audio = createAudio(url);
    } catch (e) {
      onLog(`Failed to create audio for ${file}: ${e.message || e}`);
      return;
    }

    currentBgm = { audio, file };

    // Set up event listeners using addEventListener only
    audio.addEventListener('error', () => {
      onLog(`Audio error for BGM ${file}`);
      if (currentBgm && currentBgm.audio === audio) {
        currentBgm = null;
      }
    });

    // Apply current volume
    audio.volume = bgmVolume / 100;
    audio.loop = true;

    try {
      const playPromise = audio.play();
      if (playPromise && typeof playPromise.catch === 'function') {
        playPromise.catch((err) => {
          onLog(`Play error for BGM ${file}: ${err.message || err}`);
          if (currentBgm && currentBgm.audio === audio) {
            currentBgm = null;
          }
        });
      }
    } catch (e) {
      onLog(`Play error for BGM ${file}: ${e.message || e}`);
      currentBgm = null;
    }
  }

  /**
   * Sets the volume for all sound effects.
   * @param {number} vol - Volume value from 0 to 100. Clamped if out of range.
   */
  function setSeVolume(vol) {
    seVolume = Math.max(0, Math.min(100, vol | 0));
    // Apply to all currently playing SEs
    for (const entry of activeSEs) {
      try {
        entry.audio.volume = seVolume / 100;
      } catch (e) {
        // Ignore errors setting volume
      }
    }
  }

  /**
   * Sets the volume for background music.
   * @param {number} vol - Volume value from 0 to 100. Clamped if out of range.
   */
  function setBgmVolume(vol) {
    bgmVolume = Math.max(0, Math.min(100, vol | 0));
    // Apply to current BGM if playing
    if (currentBgm) {
      try {
        currentBgm.audio.volume = bgmVolume / 100;
      } catch (e) {
        // Ignore errors setting volume
      }
    }
  }

  /**
   * Stops all sound effects and background music.
   */
  function stopAll() {
    stopAllSE();
    stopBgmInternal();
  }

  return {
    handle,
    stopAll,
    get state() {
      return {
        seVolume,
        bgmVolume,
        playing: activeSEs.length,
        bgmFile: currentBgm ? currentBgm.file : null
      };
    }
  };
}
