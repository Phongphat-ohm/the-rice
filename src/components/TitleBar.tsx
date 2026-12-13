import { useCallback, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Maximize2, Minimize2, Minus, Plus, X } from "lucide-react";
import { isTauriRuntime } from "../lib/api";
import { swal } from "../lib/swal";
import type { SessionUser } from "../types/models";
import { AppLogo } from "./AppLogo";

interface Props {
  millName?: string;
  user?: SessionUser | null;
}

export function TitleBar(props: Props) {
  if (!isTauriRuntime()) {
    return null;
  }
  return <DesktopTitleBar {...props} />;
}

function DesktopTitleBar({ millName, user }: Props) {
  const [hovered, setHovered] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);
  const [isFullscreen, setIsFullscreen] = useState(false);

  const appWindow = getCurrentWindow();

  const handleToggleFullscreen = useCallback(async () => {
    try {
      const current = await appWindow.isFullscreen();
      const next = !current;
      await appWindow.setFullscreen(next);
      setIsFullscreen(next);
      if (next) {
        void swal.toastInfo("เข้าสู่โหมดเต็มหน้าจอ (กด F11 เพื่อออก)");
      }
    } catch {
      // Ignore outside Tauri runtime
    }
  }, [appWindow]);

  useEffect(() => {
    void appWindow.isMaximized().then(setIsMaximized).catch(() => {});
    void appWindow.isFullscreen().then(setIsFullscreen).catch(() => {});

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "F11") {
        e.preventDefault();
        void handleToggleFullscreen();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [appWindow, handleToggleFullscreen]);

  const handleMinimize = () => {
    void appWindow.minimize();
  };

  const handleToggleMaximize = async () => {
    if (isFullscreen) {
      await handleToggleFullscreen();
      return;
    }
    await appWindow.toggleMaximize();
    setIsMaximized(await appWindow.isMaximized());
  };

  const handleClose = () => {
    void appWindow.close();
  };

  return (
    <header
      data-tauri-drag-region
      onDoubleClick={() => void handleToggleMaximize()}
      className="flex h-10 shrink-0 select-none items-center justify-between border-b border-stone-200/90 bg-[#efede8]/95 px-4 backdrop-blur-md"
    >
      <div
        data-tauri-drag-region
        className="flex items-center gap-2 text-xs font-semibold text-stone-700 pointer-events-none"
      >
        <AppLogo size={20} />
        <span className="font-bold text-stone-900">The Rice</span>
        {millName && (
          <>
            <span className="text-stone-400">•</span>
            <span className="text-stone-600 font-medium truncate max-w-[360px]">
              {millName}
            </span>
          </>
        )}
      </div>

      <div className="flex items-center gap-3 z-10">
        {user && (
          <div className="flex items-center gap-1.5 rounded-full bg-white/85 border border-stone-200/80 px-2.5 py-0.5 text-xs text-stone-700 shadow-2xs">
            <span
              className={`h-2 w-2 rounded-full ${
                user.is_super_admin ? "bg-amber-600" : "bg-emerald-600"
              }`}
            />
            <span className="font-semibold">{user.full_name}</span>
            <span className="text-[11px] text-stone-500">({user.role_name})</span>
          </div>
        )}

        <button
          type="button"
          onClick={() => void handleToggleFullscreen()}
          title={isFullscreen ? "ออกจากโหมดเต็มหน้าจอ (F11)" : "เปิดเต็มหน้าจอ (F11)"}
          className={`flex h-6 items-center gap-1 rounded-lg border px-2 text-[11px] font-semibold transition cursor-pointer ${
            isFullscreen
              ? "border-amber-400 bg-amber-100 text-amber-900"
              : "border-stone-300/80 bg-white/80 text-stone-600 hover:bg-white hover:text-stone-900"
          }`}
        >
          {isFullscreen ? (
            <Minimize2 className="h-3 w-3" />
          ) : (
            <Maximize2 className="h-3 w-3" />
          )}
          <span>F11</span>
        </button>

        <div
          className="flex items-center gap-2"
          onMouseEnter={() => setHovered(true)}
          onMouseLeave={() => setHovered(false)}
        >
          <button
            type="button"
            onClick={handleMinimize}
            title="ย่อหน้าต่าง"
            className="flex h-3.5 w-3.5 items-center justify-center rounded-full bg-[#febc2e] border border-[#d89e24] text-[#995700] transition active:brightness-90 cursor-pointer"
          >
            {hovered && <Minus className="h-2.5 w-2.5 stroke-[3]" />}
          </button>
          <button
            type="button"
            onClick={() => void handleToggleMaximize()}
            title={isMaximized ? "ย่อขนาดลง" : "ขยายเต็มหน้าต่าง"}
            className="flex h-3.5 w-3.5 items-center justify-center rounded-full bg-[#28c840] border border-[#1aab29] text-[#006500] transition active:brightness-90 cursor-pointer"
          >
            {hovered && <Plus className="h-2.5 w-2.5 stroke-[3]" />}
          </button>
          <button
            type="button"
            onClick={handleClose}
            title="ปิดโปรแกรม"
            className="flex h-3.5 w-3.5 items-center justify-center rounded-full bg-[#ff5f57] border border-[#e0443e] text-[#4d0000] transition active:brightness-90 cursor-pointer"
          >
            {hovered && <X className="h-2.5 w-2.5 stroke-[3]" />}
          </button>
        </div>
      </div>
    </header>
  );
}
