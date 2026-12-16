from mimic import themed_dialogs
themed_dialogs.messagebox.askyesno = lambda *a, **k: False
from mimic.app import MacroApp
from mimic.models import Macro, MacroTrigger, Action
app = MacroApp()
m = Macro(name="ic", trigger=MacroTrigger(mode="image"), actions=[Action("wait", {"seconds": 1.0})])
app.macros.append(m); app.current_macro = m
app._load_macro_to_form(m)
for mode in ("image","text","delay","image_absent"):
    m.trigger.mode = mode
    app._load_macro_to_form(m)
app.update(); app._update_selected_indicator(); app.update()
print("btn text len:", len(app.toggle_btn.cget("text")))
app.destroy(); print("OK")
