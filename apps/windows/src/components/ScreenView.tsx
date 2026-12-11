import { X } from "lucide-react";

export function ScreenView({
  frame,
  onClose,
}: {
  frame: string | null;
  onClose: () => void;
}) {
  return (
    <aside className="screen-view">
      <div className="screen-view__bar">
        <span className="micro">Remote screen</span>
        <button
          aria-label="Close screen view"
          className="window-control"
          onClick={onClose}
          type="button"
        >
          <X aria-hidden="true" size={13} strokeWidth={1.6} />
        </button>
      </div>
      {frame ? (
        <img alt="Remote screen" src={`data:image/jpeg;base64,${frame}`} />
      ) : (
        <p className="screen-view__wait">
          Start edge control and move the pointer onto the Mac, then show the screen.
        </p>
      )}
    </aside>
  );
}
