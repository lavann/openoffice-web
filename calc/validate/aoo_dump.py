# Runs under OpenOffice's own Python (2.7). Opens a spreadsheet in a running headless
# OpenOffice and writes what OpenOffice sees - contents and formatting - as JSON.
# Usage: aoo_dump.py IN.ods OUT.json [Sheet.A1=text ...]   or   aoo_dump.py --quit
import json
import sys
import time

import uno
from com.sun.star.beans import PropertyValue

PROPS = tuple(sorted((
    "CellBackColor", "CharColor", "CharHeight", "CharPosture", "CharWeight",
    "HoriJustify", "IsCellBackgroundTransparent", "NumberFormat",
)))
MAX_ROWS, MAX_COLS = 60, 26


def connect():
    local = uno.getComponentContext()
    resolver = local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", local)
    for _ in range(120):
        try:
            # tcpNoDelay: without it every remote call waits about 40 ms.
            return resolver.resolve(
                "uno:socket,host=127.0.0.1,port=2002,tcpNoDelay=1;urp;StarOffice.ComponentContext")
        except Exception:
            time.sleep(0.5)
    raise RuntimeError("OpenOffice did not start listening")


def col_name(c):
    s = ""
    c += 1
    while c > 0:
        s = chr(65 + (c - 1) % 26) + s
        c = (c - 1) // 26
    return s


def plain(v):
    return v.value if hasattr(v, "value") else v


def snapshot(doc, with_format):
    out = {}
    formats = doc.NumberFormats
    names = {}
    sheets = doc.Sheets
    for i in range(sheets.Count):
        sh = sheets.getByIndex(i)
        cur = sh.createCursor()
        cur.gotoEndOfUsedArea(False)
        used = cur.RangeAddress
        rows = min(used.EndRow + 1, MAX_ROWS)
        cols = min(used.EndColumn + 1, MAX_COLS)
        formulas = sh.getCellRangeByPosition(0, 0, cols - 1, rows - 1).getFormulaArray()
        cells = {}
        for r in range(rows):
            for c in range(cols):
                if formulas[r][c] == "":
                    continue
                cell = sh.getCellByPosition(c, r)
                entry = {"f": formulas[r][c], "s": cell.String}
                if with_format:
                    values = dict(zip(PROPS, [plain(v) for v in cell.getPropertyValues(PROPS)]))
                    key = values["NumberFormat"]
                    if key not in names:
                        names[key] = formats.getByKey(key).FormatString
                    values["NumberFormat"] = names[key]
                    entry["p"] = values
                cells[col_name(c) + str(r + 1)] = entry
        info = {"used": [used.EndRow + 1, used.EndColumn + 1], "cells": cells}
        if with_format:
            # Only the used area: each column or row object costs a slow remote call.
            info["colw"] = [sh.Columns.getByIndex(c).Width for c in range(cols)]
            info["rowh"] = [sh.Rows.getByIndex(r).Height for r in range(min(rows, 40))]
            info["charts"] = sh.Charts.Count
            info["shapes"] = sh.DrawPage.Count
            info["notes"] = sh.Annotations.Count
            info["protected"] = bool(sh.isProtected())
        out[sh.Name] = info
    return out


def arg(name, value):
    p = PropertyValue()
    p.Name = name
    p.Value = value
    return p


def main():
    ctx = connect()
    desktop = ctx.ServiceManager.createInstanceWithContext("com.sun.star.frame.Desktop", ctx)
    if sys.argv[1] == "--quit":
        try:
            desktop.terminate()
        except Exception:
            pass
        return
    # No link updates and no macros: either would raise a prompt nobody can answer.
    options = (arg("Hidden", True), arg("UpdateDocMode", 0), arg("MacroExecutionMode", 0))
    doc = desktop.loadComponentFromURL(uno.systemPathToFileUrl(sys.argv[1]), "_blank", 0, options)
    if doc is None:
        raise RuntimeError("OpenOffice could not open " + sys.argv[1])
    # Optional edits (Sheet.A1=text), made by OpenOffice itself as a reference.
    for edit in sys.argv[3:]:
        target, text = edit.split("=", 1)
        sheet, cell = target.rsplit(".", 1)
        doc.Sheets.getByName(sheet).getCellRangeByName(cell).setFormula(text)
    result = {"loaded": snapshot(doc, True)}
    doc.calculateAll()
    result["recalculated"] = snapshot(doc, False)
    doc.close(True)
    with open(sys.argv[2], "w") as f:
        json.dump(result, f)


main()
