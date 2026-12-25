"""Entry point for Mimic."""

import socket
import sys

from mimic.capture import set_dpi_awareness

_LOCK_PORT = 48765
_lock_socket = None


def _acquire_single_instance() -> bool:
    """Prevent multiple app instances via a localhost port lock (U12)."""
    global _lock_socket
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 0)
        s.bind(("127.0.0.1", _LOCK_PORT))
        s.listen(1)
        _lock_socket = s
        return True
    except OSError:
        return False


def main() -> None:
    # File logging must never prevent the app from starting.
    try:
        from mimic.logs import setup_logging

        setup_logging()
    except Exception:
        pass

    # Pre-launch update check; ANY failure here must never block the app.
    try:
        from mimic.updater import run_updater

        if not run_updater():
            return
    except Exception:
        pass

    set_dpi_awareness()
    if not _acquire_single_instance():
        try:
            import tkinter as tk
            from tkinter import messagebox

            root = tk.Tk()
            root.withdraw()
            messagebox.showwarning(
                "Already Running",
                "Mimic is already running.",
            )
            root.destroy()
        except Exception:
            print("Mimic is already running.", file=sys.stderr)
        return

    from mimic.app import MacroApp

    app = MacroApp()
    app.mainloop()


if __name__ == "__main__":
    main()
