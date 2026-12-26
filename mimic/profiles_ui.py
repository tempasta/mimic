"""Profile panel, profile operations and import/export (mixin for MacroApp)."""

import tkinter as tk
from tkinter import ttk, filedialog

from .themed_dialogs import messagebox, simpledialog

from . import importexport, stats
from .dialogs import ExportDialog, ImportDialog
from .models import Profile
from .theme import button_text, divider


class ProfilesUIMixin:
    def _build_profile_card(self, left):
        profile_card = ttk.LabelFrame(left, text="Profile", padding=6)
        profile_card.pack(fill=tk.X, pady=(0, 6))

        self.profile_var = tk.StringVar()
        self.profile_cb = ttk.Combobox(
            profile_card, textvariable=self.profile_var, state="readonly"
        )
        self.profile_cb.pack(fill=tk.X)
        self.profile_cb.bind("<<ComboboxSelected>>", self._on_profile_changed)

        pbtns = ttk.Frame(profile_card)
        pbtns.pack(fill=tk.X, pady=(6, 2))
        ttk.Button(pbtns, text=button_text("＋", "New"), command=self._new_profile).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )
        ttk.Button(pbtns, text=button_text("✎", "Rename"), command=self._rename_profile).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )
        ttk.Button(pbtns, text=button_text("✕", "Delete"), command=self._delete_profile).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )

        divider(profile_card).pack(fill=tk.X, pady=6)

        iobtns = ttk.Frame(profile_card)
        iobtns.pack(fill=tk.X, pady=(3, 0))
        ttk.Button(
            iobtns, text=button_text("⬇", "Import (Base64)"), command=self._import_base64
        ).pack(side=tk.LEFT, expand=True, fill=tk.X, padx=2)
        ttk.Button(iobtns, text=button_text("⬇", "Import .txt"), command=self._import_file).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )

        iobtns2 = ttk.Frame(profile_card)
        iobtns2.pack(fill=tk.X, pady=(3, 0))
        ttk.Button(
            iobtns2, text=button_text("⬆", "Export Profile"), command=self._export_profile
        ).pack(side=tk.LEFT, expand=True, fill=tk.X, padx=2)
        ttk.Button(iobtns2, text=button_text("⬆", "Export Macro"), command=self._export_macro).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )

        ttk.Button(
            profile_card, text=button_text("⌫", "Clean Unused Images"), command=self._cleanup_assets
        ).pack(fill=tk.X, padx=2, pady=(6, 0))

    # ------------------------------------------------------------- Profiles
    def _refresh_profile_list(self):
        self.profile_cb["values"] = [p.name for p in self.profiles]
        if self.current_profile:
            self.profile_var.set(self.current_profile.name)

    def _switch_profile(self, profile: Profile, mark_dirty: bool = True):
        self.manager.stop_all()
        self.current_profile = profile
        self.macros = profile.macros
        self.current_macro = self.macros[0] if self.macros else None
        self._refresh_profile_list()
        self._refresh_macro_list()
        if self.current_macro:
            self._load_macro_to_form(self.current_macro)
        else:
            self._clear_form()
        self._refresh_hotkeys()
        if mark_dirty:
            self._mark_dirty(True)

    def _on_profile_changed(self, _event=None):
        name = self.profile_var.get()
        if self.current_profile and name == self.current_profile.name:
            return
        profile = next((p for p in self.profiles if p.name == name), None)
        if profile:
            self._switch_profile(profile)

    def _new_profile(self):
        name = simpledialog.askstring("New Profile", "Enter profile name:", parent=self)
        if not name or not name.strip():
            return
        name = name.strip()
        if any(p.name == name for p in self.profiles):
            messagebox.showerror(
                "Duplicate Name", f"A profile named '{name}' already exists.", parent=self
            )
            return
        self._push_undo()
        profile = Profile(name=name, macros=[])
        self.profiles.append(profile)
        self._save_state()
        self._switch_profile(profile)
        self.log(f"Created profile '{name}'.")

    def _rename_profile(self):
        if not self.current_profile:
            return
        old = self.current_profile.name
        new = simpledialog.askstring(
            "Rename Profile", "Profile name:", initialvalue=old, parent=self
        )
        if not new or not new.strip() or new.strip() == old:
            return
        new = new.strip()
        if any(p.name == new for p in self.profiles):
            messagebox.showerror(
                "Duplicate Name", f"A profile named '{new}' already exists.", parent=self
            )
            return
        self._push_undo()
        self.current_profile.name = new
        stats.rename_profile(old, new)
        self._save_state()
        self._refresh_profile_list()
        self.log(f"Renamed profile '{old}' -> '{new}'.")

    def _delete_profile(self):
        if not self.current_profile:
            return
        name = self.current_profile.name
        if self.settings.get("confirm_delete", True) and not messagebox.askyesno(
            "Delete Profile", f"Delete profile '{name}' and its macros?", parent=self
        ):
            return
        self._push_undo()
        self.manager.stop_all()
        stats.forget_profile(name)
        self.profiles = [p for p in self.profiles if p is not self.current_profile]
        if not self.profiles:
            self.profiles = [Profile(name="Default", macros=[])]
        self._save_state()
        self._switch_profile(self.profiles[0], mark_dirty=False)
        self.log(f"Deleted profile '{name}'.")

    # --------------------------------------------------------- Import/Export
    def _export_profile(self):
        if not self.current_profile:
            messagebox.showinfo("No Profile", "Select a profile first.", parent=self)
            return
        try:
            data = importexport.export_profile_b64(self.current_profile)
        except Exception as exc:
            messagebox.showerror("Export Failed", str(exc), parent=self)
            return
        self.log(f"Exported profile '{self.current_profile.name}'.")
        ExportDialog(self, f"Export Profile - {self.current_profile.name}", data)

    def _export_macro(self):
        if not self.current_macro:
            messagebox.showinfo("No Macro", "Select a macro first.", parent=self)
            return
        try:
            data = importexport.export_macro_b64(self.current_macro)
        except Exception as exc:
            messagebox.showerror("Export Failed", str(exc), parent=self)
            return
        self.log(f"Exported macro '{self.current_macro.name}'.")
        ExportDialog(self, f"Export Macro - {self.current_macro.name}", data)

    def _import_base64(self):
        dlg = ImportDialog(self)
        self.wait_window(dlg)
        if dlg.result:
            self._import_string(dlg.result)

    def _import_file(self):
        path = filedialog.askopenfilename(
            parent=self,
            title="Import from .txt",
            filetypes=[("Text file", "*.txt"), ("All files", "*.*")],
        )
        if not path:
            return
        try:
            with open(path, "r", encoding="utf-8") as fh:
                content = fh.read()
        except OSError as exc:
            messagebox.showerror("Read Failed", str(exc), parent=self)
            return
        self._import_string(content)

    def _import_string(self, text: str):
        try:
            payload = importexport.decode_import(text)
        except Exception as exc:
            messagebox.showerror(
                "Invalid Import", f"Could not decode import string:\n{exc}", parent=self
            )
            return
        if not messagebox.askyesno(
            "Import Warning",
            "Imported macros can perform clicks, key presses, run commands and send "
            "network requests (webhooks) on your machine.\n\n"
            "Only continue if you trust the source of this import.",
            parent=self,
        ):
            self.log("Import cancelled.")
            return
        self._push_undo()
        kind = payload.get("type")
        if kind == "profile":
            name = importexport.unique_profile_name(
                payload.get("name") or "Imported Profile",
                [p.name for p in self.profiles],
            )
            macros = importexport.materialize_macros(name, payload)
            profile = Profile(name=name, macros=macros)
            self.profiles.append(profile)
            self._save_state()
            self._switch_profile(profile)
            self.log(f"Imported profile '{name}' ({len(macros)} macro(s)).")
        elif kind == "macro":
            if not self.current_profile:
                profile = Profile(name="Default", macros=[])
                self.profiles.append(profile)
                self._switch_profile(profile, mark_dirty=False)
            macros = importexport.materialize_macros(self.current_profile.name, payload)
            existing = [m.name for m in self.macros]
            for macro in macros:
                macro.name = importexport.unique_macro_name(macro.name, existing)
                existing.append(macro.name)
                self.macros.append(macro)
            self._save_state()
            self._refresh_macro_list()
            self._refresh_hotkeys()
            if macros and self.current_macro is None:
                self.current_macro = macros[0]
                self._load_macro_to_form(self.current_macro)
            self.log(f"Imported {len(macros)} macro(s) into profile '{self.current_profile.name}'.")
