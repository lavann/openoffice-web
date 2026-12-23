# Runs under OpenOffice's own Python (2.7). Opens a spreadsheet in a running headless
# OpenOffice and writes what OpenOffice sees - contents and formatting - as JSON.
# Usage: aoo_dump.py IN.ods OUT.json [Sheet.A1=text ...]   or   aoo_dump.py --quit
import json
import os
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


def listed(container, describe):
    # Name -> description of each member. An empty list of names comes back as a non-tuple.
    names = container.getElementNames()
    out = {}
    for n in names if isinstance(names, tuple) else ():
        if n.startswith("unnamed"):
            # OpenOffice's own scratch range, created by some operations; not part of the file.
            continue
        try:
            out[n] = describe(container.getByName(n))
        except Exception:
            out[n] = "unreadable"
    return out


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
                    values["Merged"] = bool(cell.getIsMerged())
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
            # Addresses kept outside formulas, which must follow inserted and deleted lines.
            area = lambda a: [a.Sheet, a.StartColumn, a.StartRow, a.EndColumn, a.EndRow]
            info["print"] = [area(a) for a in sh.getPrintAreas()]
            info["chartRanges"] = [[area(a) for a in sh.Charts.getByIndex(k).getRanges()] for k in range(sh.Charts.Count)]
            info["names"] = listed(doc.NamedRanges, lambda x: x.Content)
            info["dbRanges"] = listed(doc.DatabaseRanges, lambda x: area(x.DataArea))
        out[sh.Name] = info
    return out


def arg(name, value):
    p = PropertyValue()
    p.Name = name
    p.Value = value
    return p


def operate(doc, name, spec):
    # The same operations as the engine's edit tool, done by OpenOffice.
    source, target = spec.split(">", 1)
    sheet_name, cells = source.split(".", 1)
    sh = doc.Sheets.getByName(sheet_name)
    if name in ("@insrows", "@delrows", "@inscols", "@delcols"):
        if name.endswith("rows"):
            lines, at = sh.Rows, int(cells) - 1
        else:
            lines, at = sh.Columns, sh.getCellRangeByName(cells + "1").CellAddress.Column
        if name.startswith("@ins"):
            lines.insertByIndex(at, int(target))
        else:
            lines.removeByIndex(at, int(target))
        return
    src = sh.getCellRangeByName(cells)
    if name == "@sort":
        from com.sun.star.table import TableSortField
        field = TableSortField()
        column = sh.getCellRangeByName(target.rstrip("+-") + "1").CellAddress.Column
        field.Field = column - src.RangeAddress.StartColumn
        field.IsAscending = not target.endswith("-")
        field.IsCaseSensitive = False
        desc = list(src.createSortDescriptor())
        for p in desc:
            if p.Name == "SortFields":
                p.Value = uno.Any("[]com.sun.star.table.TableSortField", (field,))
            elif p.Name == "ContainsHeader":
                p.Value = False
        uno.invoke(src, "sort", (uno.Any("[]com.sun.star.beans.PropertyValue", tuple(desc)),))
        return
    dst = sh.getCellRangeByName(target).RangeAddress
    a = src.RangeAddress
    if name == "@move":
        sh.moveRange(sh.getCellByPosition(dst.StartColumn, dst.StartRow).CellAddress, a)
        return
    # Copy, repeating the block when the destination is a whole multiple of it.
    h, w = a.EndRow - a.StartRow + 1, a.EndColumn - a.StartColumn + 1
    dh, dw = dst.EndRow - dst.StartRow + 1, dst.EndColumn - dst.StartColumn + 1
    down = dh // h if dh % h == 0 else 1
    across = dw // w if dw % w == 0 else 1
    for i in range(down):
        for k in range(across):
            sh.copyRange(sh.getCellByPosition(dst.StartColumn + k * w, dst.StartRow + i * h).CellAddress, a)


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
        if target.startswith("@"):
            operate(doc, target, text)
            continue
        sheet, cell = target.rsplit(".", 1)
        doc.Sheets.getByName(sheet).getCellRangeByName(cell).setFormula(text)
    if os.environ.get("AOO_SAVE"):
        # Keep OpenOffice's own version of the edited file, to see how it writes things.
        doc.storeToURL(uno.systemPathToFileUrl(os.environ["AOO_SAVE"]), ())
    result = {"loaded": snapshot(doc, True)}
    doc.calculateAll()
    result["recalculated"] = snapshot(doc, False)
    doc.close(True)
    with open(sys.argv[2], "w") as f:
        json.dump(result, f)


main()
