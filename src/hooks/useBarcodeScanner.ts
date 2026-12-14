import { useEffect, useRef } from "react";

export type ScanFeedbackKind = "success" | "duplicate" | "error";

let sharedAudioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === "undefined") return null;
  const Ctor =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  if (!sharedAudioCtx) {
    sharedAudioCtx = new Ctor();
  }
  if (sharedAudioCtx.state === "suspended") {
    void sharedAudioCtx.resume().catch(() => {});
  }
  return sharedAudioCtx;
}

/**
 * Play distinct offline Web Audio feedback tones for QR/barcode scans:
 * - success: crisp rising double beep
 * - duplicate: medium amber warning tone
 * - error: low buzz tone
 */
export function playScanFeedbackSound(kind: ScanFeedbackKind): void {
  const ctx = getAudioContext();
  if (!ctx) return;

  try {
    const now = ctx.currentTime;
    const playTone = (freq: number, startOffset: number, duration: number, type: OscillatorType) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = type;
      osc.frequency.setValueAtTime(freq, now + startOffset);
      gain.gain.setValueAtTime(0.001, now + startOffset);
      gain.gain.exponentialRampToValueAtTime(0.18, now + startOffset + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.001, now + startOffset + duration);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + startOffset);
      osc.stop(now + startOffset + duration + 0.02);
    };

    if (kind === "success") {
      playTone(880, 0, 0.09, "sine");
      playTone(1320, 0.09, 0.12, "sine");
    } else if (kind === "duplicate") {
      playTone(520, 0, 0.14, "triangle");
      playTone(520, 0.17, 0.14, "triangle");
    } else {
      playTone(220, 0, 0.28, "sawtooth");
    }
  } catch {
    // Ignore Web Audio errors on restricted devices
  }
}

export interface UseBarcodeScannerOptions {
  enabled: boolean;
  onScan: (code: string) => void;
  /** Minimum characters to accept as a barcode scan (default: 4) */
  minLength?: number;
  /** Maximum milliseconds between keystrokes from a USB wedge scanner (default: 65ms) */
  maxInterKeyMs?: number;
  /** Deduplication cooldown for the same code in milliseconds (default: 1500ms) */
  dedupMs?: number;
  /** Allow capturing even when an input field is focused (default: false) */
  captureInInputs?: boolean;
}

/**
 * Captures USB keyboard-wedge barcode/QR scanner input globally (fast keystroke burst
 * ending in Enter) with built-in 1.5s duplicate cooldown.
 */
export function useBarcodeScanner({
  enabled,
  onScan,
  minLength = 4,
  maxInterKeyMs = 65,
  dedupMs = 1500,
  captureInInputs = false,
}: UseBarcodeScannerOptions): void {
  const onScanRef = useRef(onScan);
  onScanRef.current = onScan;

  const bufferRef = useRef("");
  const lastKeyAtRef = useRef(0);
  const lastCodeRef = useRef<{ code: string; at: number } | null>(null);

  useEffect(() => {
    if (!enabled) {
      bufferRef.current = "";
      return;
    }

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;

      if (!captureInInputs) {
        const target = e.target as HTMLElement | null;
        const tag = target?.tagName?.toLowerCase();
        if (
          tag === "input" ||
          tag === "textarea" ||
          tag === "select" ||
          target?.isContentEditable
        ) {
          return;
        }
      }

      const now = Date.now();
      if (now - lastKeyAtRef.current > maxInterKeyMs) {
        bufferRef.current = "";
      }
      lastKeyAtRef.current = now;

      if (e.key === "Enter") {
        const code = bufferRef.current.trim();
        bufferRef.current = "";
        if (code.length < minLength) return;

        e.preventDefault();
        const prev = lastCodeRef.current;
        if (prev && prev.code === code && now - prev.at < dedupMs) {
          playScanFeedbackSound("duplicate");
          return;
        }
        lastCodeRef.current = { code, at: now };
        onScanRef.current(code);
        return;
      }

      if (e.key.length === 1) {
        bufferRef.current += e.key;
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      bufferRef.current = "";
    };
  }, [enabled, minLength, maxInterKeyMs, dedupMs, captureInInputs]);
}
