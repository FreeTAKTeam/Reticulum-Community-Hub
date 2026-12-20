import { describe, expect, it } from "vitest";
import {
  escapeCsvCell,
  isCsvFilename,
  normalizeCsvRows,
  parseCsvRows,
  parseUploadedCsvBytes,
  serializeCsvRows
} from "./checklist-csv";
import {
  buildChecklistDetailColumns,
  buildChecklistDetailRows,
  buildChecklistTemplateSelectionKey,
  checklistOriginLabel,
  collectChecklistTemplateOptions,
  formatDueRelativeMinutesLabel,
  mapChecklistRawToView,
  parseChecklistTemplateSelectionKey,
  progressWidth,
  resolveChecklistTaskName,
  statusChipClass
} from "./checklist-presentation";

describe("checklist-csv utilities", () => {
  it("parses quoted cells, escaped quotes, CRLF, and strips UTF-8 BOM", () => {
    const raw = "\uFEFFTask,\"Notes, Extra\"\r\nCheck radio,\"Say \"\"hello\"\"\"\r\n\r\n";
    const normalized = normalizeCsvRows(parseCsvRows(raw));
    expect(normalized).toEqual([
      ["Task", "Notes, Extra"],
      ["Check radio", 'Say "hello"']
    ]);
    expect(escapeCsvCell('a,"b"')).toBe('"a,""b"""');
    expect(serializeCsvRows(normalized)).toBe('Task,"Notes, Extra"\nCheck radio,"Say ""hello"""');
  });

  it("validates csv extension and parses uploaded bytes", () => {
    expect(isCsvFilename("checklist.CSV")).toBe(true);
    expect(isCsvFilename("checklist.cvf")).toBe(true);
    expect(isCsvFilename("notes.txt")).toBe(false);

    const bytes = new TextEncoder().encode("Task,Owner\nVerify link,Alpha\n");
    const parsed = parseUploadedCsvBytes("ops.csv", bytes);
    expect(parsed.headers).toEqual(["Task", "Owner"]);
    expect(parsed.rows).toEqual([["Verify link", "Alpha"]]);
    expect(parsed.base64.length).toBeGreaterThan(0);
  });
});

describe("checklist-presentation utilities", () => {
  it("round-trips template selection keys", () => {
    const key = buildChecklistTemplateSelectionKey("tmpl-1", "template");
    expect(key).toBe("template::tmpl-1");
    expect(parseChecklistTemplateSelectionKey(key)).toEqual({ uid: "tmpl-1", sourceType: "template" });
    expect(parseChecklistTemplateSelectionKey("csv_import::chk-9")).toEqual({
      uid: "chk-9",
      sourceType: "csv_import"
    });
  });

  it("formats due relative minutes, progress, origin, and chips", () => {
    expect(formatDueRelativeMinutesLabel(75)).toBe("T+01:15");
    expect(formatDueRelativeMinutesLabel(-15)).toBe("T-00:15");
    expect(progressWidth(66.6)).toBe("67%");
    expect(statusChipClass("COMPLETE")).toBe("checklist-chip-success");
    expect(statusChipClass("LATE")).toBe("checklist-chip-warning");
    expect(checklistOriginLabel("CSV_IMPORT")).toBe("CSV IMPORT");
  });

  it("maps checklist raw records to views, detail columns, detail rows, and template options", () => {
    const raw = {
      uid: "chk-1",
      mission_id: "m-1",
      name: "Comms Check",
      origin_type: "CSV_IMPORT",
      progress_percent: 50,
      columns: [
        { column_uid: "c-due", column_name: "Due", system_key: "DUE_RELATIVE_DTG", display_order: 1 },
        { column_uid: "c-task", column_name: "Task", column_type: "SHORT_STRING", display_order: 2 },
        { column_uid: "c-notes", column_name: "Notes", column_type: "LONG_STRING", display_order: 3 }
      ],
      tasks: [
        {
          task_uid: "t-1",
          number: 1,
          task_status: "COMPLETE",
          due_relative_minutes: 30,
          cells: [
            { column_uid: "c-task", value: "Power on node" },
            { column_uid: "c-notes", value: "Verify voltage" }
          ]
        }
      ]
    };

    expect(resolveChecklistTaskName(raw, raw.tasks[0])).toBe("Power on node");
    const view = mapChecklistRawToView(raw);
    expect(view?.complete_count).toBe(1);
    expect(view?.tasks[0].name).toBe("Power on node");
    expect(view?.tasks[0].description).toBe("Verify voltage");

    const cols = buildChecklistDetailColumns(raw);
    expect(cols.map((c) => c.name)).toEqual(["Task", "Notes"]);

    const rows = buildChecklistDetailRows(raw);
    expect(rows[0].done).toBe(true);
    expect(rows[0].due).toBe("T+00:30");
    expect(rows[0].column_values["c-task"]).toBe("Power on node");

    const options = collectChecklistTemplateOptions(
      [{ uid: "tmpl-1", template_name: "Server Tmpl", columns: [{ column_uid: "c1" }] }],
      [raw]
    );
    expect(options.map((o) => `${o.source_type}:${o.uid}`)).toEqual(["template:tmpl-1", "csv_import:chk-1"]);
  });
});
