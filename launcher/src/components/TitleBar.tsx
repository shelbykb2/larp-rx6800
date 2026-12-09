import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";
import { Wordmark } from "./Wordmark";

export function TitleBar() {
  const win = getCurrentWindow();
  return (
    <div
      data-tauri-drag-region
      className="titlebar relative z-50 flex h-8 shrink-0 select-none items-center justify-end px-2"
    >
      <span data-tauri-drag-region className="titlebar-name mr-auto">
        <Wordmark size={12} />
        <span data-tauri-drag-region>rx6800 launcher</span>
      </span>
      <div className="flex items-center gap-0.5">
        <WinButton onClick={() => win.minimize()} label="Minimize">
          <Minus size={14} />
        </WinButton>
        <WinButton onClick={() => win.toggleMaximize()} label="Maximize">
          <Square size={11} />
        </WinButton>
        <WinButton onClick={() => win.close()} label="Close" danger>
          <X size={14} />
        </WinButton>
      </div>
    </div>
  );
}

function WinButton({ children, onClick, label, danger }: { children: React.ReactNode; onClick: () => void; label: string; danger?: boolean }) {
  return (
    <button
      aria-label={label}
      onClick={onClick}
      className={`grid h-7 w-9 place-items-center text-white/45 transition-colors duration-150 hover:text-white ${
        danger ? "hover:bg-red-600/90" : "hover:bg-white/10"
      }`}
    >
      {children}
    </button>
  );
}
