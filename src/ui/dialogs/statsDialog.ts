// Run Statistics dialog: per-macro rows with Refresh and Reset Stats.

import { button, el } from "../../lib/dom";
import * as api from "../../api";
import { errorMessage } from "../../api";
import { fmtLast } from "../../lib/format";
import type { MacroStatsRow } from "../../types";
import { openModal } from "./modal";
import { showConfirm, showMessage } from "./confirmDialog";

export function openStatsDialog(profileName: string, macroNames: string[]): void {
  const errorNode = el("div", { class: "modal-error hidden" });
  const tbody = el("tbody");
  const table = el(
    "table",
    { class: "dialog-table" },
    el(
      "thead",
      undefined,
      el(
        "tr",
        undefined,
        el("th", { text: "Macro" }),
        el("th", { class: "num", text: "Runs" }),
        el("th", { class: "num", text: "OK" }),
        el("th", { class: "num", text: "Fail" }),
        el("th", { class: "num", text: "Avg (s)" }),
        el("th", { class: "num", text: "Last Run" }),
      ),
    ),
    tbody,
  );
  const wrap = el("div", { class: "dialog-table-wrap" }, table);

  const renderRows = (rows: MacroStatsRow[]) => {
    tbody.replaceChildren();
    const byName = new Map(rows.map((row) => [row.macro_name, row]));
    const names = [...macroNames];
    for (const row of rows) {
      if (!names.includes(row.macro_name)) {
        names.push(row.macro_name);
      }
    }
    for (const name of names) {
      const row = byName.get(name);
      const runs = row?.runs ?? 0;
      const avg = runs > 0 ? (row?.avg_seconds ?? (row?.total_seconds ?? 0) / runs).toFixed(2) : "-";
      tbody.appendChild(
        el(
          "tr",
          undefined,
          el("td", { text: name }),
          el("td", { class: "num", text: String(runs) }),
          el("td", { class: "num", text: String(row?.successes ?? 0) }),
          el("td", { class: "num", text: String(row?.failures ?? 0) }),
          el("td", { class: "num", text: avg }),
          el("td", { class: "num", text: fmtLast(row?.last_run ?? 0) }),
        ),
      );
    }
  };

  const load = async () => {
    errorNode.classList.add("hidden");
    try {
      const rows = await api.getStats(profileName);
      renderRows(rows);
    } catch (error) {
      errorNode.textContent = errorMessage(error);
      errorNode.classList.remove("hidden");
      renderRows([]);
    }
  };

  const handle = openModal({
    title: `Run Statistics - ${profileName}`,
    size: "lg",
    body: [wrap, errorNode],
    footer: null,
  });

  const reset = async () => {
    const confirmed = await showConfirm({
      title: "Reset Stats",
      message: `Clear run statistics for profile '${profileName}'?`,
      confirmLabel: "Reset",
      danger: true,
    });
    if (!confirmed) {
      return;
    }
    try {
      await api.resetStats(profileName);
      await load();
    } catch (error) {
      await showMessage("Reset Failed", errorMessage(error), "error");
    }
  };

  handle.setFooter([
    button(
      "Refresh",
      () => {
        void load();
      },
      { iconName: "refresh-cw" },
    ),
    button(
      "Reset Stats",
      () => {
        void reset();
      },
      { iconName: "trash", variant: "danger" },
    ),
    el("div", { class: "spacer" }),
    button(
      "Close",
      () => {
        handle.close();
      },
      { iconName: "x", variant: "ghost" },
    ),
  ]);
  void load();
}
