from mimic import themed_dialogs
themed_dialogs.messagebox.askyesno = lambda *a, **k: False
from mimic.app import MacroApp
from mimic.models import Macro, MacroTrigger, Action
app = MacroApp()
m = Macro(name="sm", trigger=MacroTrigger(mode="image"), actions=[Action("wait", {"seconds": 1.0})])
app.macros.append(m); app.current_macro = m
for mode in ("image","text","delay","image_absent"):
    m.trigger.mode = mode
    app._load_macro_to_form(m)
    app.update()
print("det h:", app.dynamic_trig_frame.winfo_height(), "log h:", app.log_text.winfo_height())
app.destroy(); print("OK")
