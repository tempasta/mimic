"""Console log panel for the main window (mixin for MacroApp)."""

import os
import re
import time
import tkinter as tk
from tkinter import ttk, filedialog

from .themed_dialogs import messagebox
from .theme import PALETTE, button_text, style_text


class LogConsoleMixin:
    def _build_log_console(self, right):
        log_box = ttk.LabelFrame(right, text="Console", padding=6)
        log_box.pack(fill=tk.BOTH, expand=True)

        log_bar = ttk.Frame(log_box)
        log_bar.pack(fill=tk.X, pady=(0, 4))
        ttk.Label(log_bar, text="Level:").pack(side=tk.LEFT)
        self.log_level_var = tk.StringVar(value="All")
        lvl_cb = ttk.Combobox(
            log_bar,
            textvariable=self.log_level_var,
            values=["All", "Info", "Success", "Warning", "Error"],
            state="readonly",
            width=9,
        )
        lvl_cb.pack(side=tk.LEFT, padx=4)
        lvl_cb.bind("<<ComboboxSelected>>", lambda _e: self._render_log())
        ttk.Label(log_bar, text="Find:").pack(side=tk.LEFT, padx=(10, 0))
        self.log_search_var = tk.StringVar()
        self.log_search_var.trace_add("write", lambda *_a: self._render_log())
        ttk.Entry(log_bar, textvariable=self.log_search_var, width=20).pack(side=tk.LEFT, padx=4)
        ttk.Button(log_bar, text=button_text("⌫", "Clear"), command=self._clear_log).pack(
            side=tk.RIGHT, padx=2
        )
        ttk.Button(log_bar, text=button_text("⤓", "Save Log..."), command=self._save_log).pack(
            side=tk.RIGHT, padx=2
        )
        self.log_text = tk.Text(log_box, height=6, state=tk.DISABLED, wrap=tk.WORD)
        style_text(self.log_text, font=("Consolas", 9))
        self.log_text.configure(bg=PALETTE["log_bg"], padx=8, pady=6, spacing1=1, spacing3=1)
        self.log_text.tag_configure("time", foreground=PALETTE["muted"])
        self.log_text.tag_configure(
            "macro", foreground=PALETTE["accent_soft"], font=("Consolas", 9, "bold")
        )
        self.log_text.tag_configure("error", foreground=PALETTE["danger"])
        self.log_text.tag_configure("warning", foreground=PALETTE["warning"])
        self.log_text.tag_configure("success", foreground=PALETTE["success"])
        self.log_text.tag_configure("info", foreground=PALETTE["text"])
        self.log_text.tag_configure("dim", foreground=PALETTE["muted"])
        self.log_text.pack(fill=tk.BOTH, expand=True)

    # ------------------------------------------------------------- Logging
    LEVEL_GLYPHS = {"info": "•", "success": "✔", "warning": "❗", "error": "✖"}

    @staticmethod
    def _classify(msg: str) -> str:
        low = msg.lower()
        if any(w in low for w in ("error", "failed", "exception", "traceback")):
            return "error"
        if any(
            w in low for w in ("warn", "missing", "not found", "invalid", "skipped", "no template")
        ):
            return "warning"
        if any(
            w in low
            for w in (
                " saved ",
                " loaded ",
                "created ",
                "imported ",
                "exported ",
                "removed ",
                "updated ",
                "complete",
                "started",
                "resumed ",
                "stopped",
                " found",
                "on (loop",
                "captured",
            )
        ):
            return "success"
        return "info"

    def log(self, msg: str):
        line = f"[{time.strftime('%H:%M:%S')}] {msg}"
        level = self._classify(msg)

        def _append():
            self._log_entries.append((level, line))
            if len(self._log_entries) > 3000:
                del self._log_entries[:1000]
            if self._passes_filter(level, line):
                self._insert_log_line(level, line)

        self.after(0, _append)

    def _passes_filter(self, level: str, line: str) -> bool:
        want = self.log_level_var.get() if hasattr(self, "log_level_var") else "All"
        if want != "All" and level.lower() != want.lower():
            return False
        query = self.log_search_var.get().strip().lower() if hasattr(self, "log_search_var") else ""
        return not query or query in line.lower()

    def _write_log_entry(self, level: str, line: str):
        """Write one log line with a muted timestamp and a colored body."""
        match = re.match(r"^\[(\d{2}:\d{2}:\d{2})\]\s?(.*)$", line)
        self.log_text.insert(tk.END, " ")
        self.log_text.insert(tk.END, self.LEVEL_GLYPHS.get(level, "•"), level)
        if not match:
            self.log_text.insert(tk.END, " " + line + "\n", level)
            return
        ts, body = match.groups()
        self.log_text.insert(tk.END, f" {ts}  ", "time")
        prefix = re.match(r"^(\[[^\]]+\])\s?(.*)$", body)
        if prefix:
            tag, rest = prefix.groups()
            self.log_text.insert(tk.END, tag + " ", "macro")
            self.log_text.insert(tk.END, rest + "\n", level)
        else:
            self.log_text.insert(tk.END, body + "\n", level)

    def _insert_log_line(self, level: str, line: str):
        self.log_text.configure(state=tk.NORMAL)
        self._write_log_entry(level, line)
        self.log_text.see(tk.END)
        self.log_text.configure(state=tk.DISABLED)

    def _render_log(self):
        self.log_text.configure(state=tk.NORMAL)
        self.log_text.delete("1.0", tk.END)
        for level, line in self._log_entries:
            if self._passes_filter(level, line):
                self._write_log_entry(level, line)
        self.log_text.see(tk.END)
        self.log_text.configure(state=tk.DISABLED)

    def _clear_log(self):
        self._log_entries.clear()
        self._render_log()

    def _save_log(self):
        path = filedialog.asksaveasfilename(
            parent=self,
            title="Save Log",
            defaultextension=".txt",
            filetypes=[("Text file", "*.txt"), ("All files", "*.*")],
        )
        if not path:
            return
        try:
            with open(path, "w", encoding="utf-8") as fh:
                fh.write("\n".join(line for _lvl, line in self._log_entries))
            self.log(f"Saved log to {os.path.basename(path)}.")
        except OSError as exc:
            messagebox.showerror("Save Failed", str(exc), parent=self)
