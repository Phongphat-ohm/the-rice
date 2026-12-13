import type { Content, ContentCanvas, ContentQr } from "pdfmake/interfaces";

interface QrBuildOptions {
  value: string;
  size: number;
  eccLevel?: "L" | "M" | "Q" | "H";
  alignment?: "left" | "center" | "right";
  margin?: [number, number, number, number];
  width?: number;
}

/**
 * Builds a crisp square QR code sized to the exact target PDF points (`size x size`).
 *
 * pdfmake's built-in `qr` node floors module widths to integers (`Math.floor(fit / n)`),
 * which shrinks a 21x21 QR down to 42pt inside a 62pt slot. Measuring at high resolution
 * and scaling the vector rectangles uniformly preserves a 1:1 square aspect ratio while
 * filling the allocated vertical space cleanly.
 */
export async function buildExactQrContent({
  value,
  size,
  eccLevel = "M",
  alignment,
  margin,
  width,
}: QrBuildOptions): Promise<Content> {
  try {
    const mod = await import("pdfmake/js/qrEnc");
    const measurer = mod.default ?? (mod as unknown as { measure?: typeof mod.default.measure });
    if (measurer && typeof measurer.measure === "function") {
      const measured = measurer.measure({
        qr: value,
        eccLevel,
        fit: 1000,
      });
      const rawSize = measured._width ?? 0;
      const rawRects = measured._canvas ?? [];

      if (rawSize > 0 && rawRects.length > 0) {
        const scale = size / rawSize;
        const canvasNode: ContentCanvas = {
          canvas: rawRects.map((r) => ({
            type: "rect" as const,
            x: r.x * scale,
            y: r.y * scale,
            w: r.w * scale,
            h: r.h * scale,
            lineWidth: 0,
            color: r.color,
          })),
          ...(alignment ? { alignment } : {}),
          ...(margin ? { margin } : {}),
          ...(width !== undefined ? { width } : {}),
        };
        return canvasNode;
      }
    }
  } catch {
    // Fall back to pdfmake's built-in QR node if module import is unavailable.
  }

  const fallback: ContentQr = {
    qr: value,
    fit: size,
    eccLevel,
    ...(alignment ? { alignment } : {}),
    ...(margin ? { margin } : {}),
    ...(width !== undefined ? { width } : {}),
  };
  return fallback;
}
