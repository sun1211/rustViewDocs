// Sheet-kind open dispatch (GridCraft engine/io.rs routing: xlsx, xlsb, xls, ods, csv).

import { UnsupportedFormatError, type SheetHandle } from "@viewdocs/core";
import type { CompoundFile } from "../package/cfb.js";
import type { OpcPackage } from "../package/opc.js";
import type { OpenDeps } from "../word/open.js";
import { readCsv } from "./csv.js";
import { createSheetHandle } from "./handle.js";
import type { WorkbookModel } from "./model.js";
import { readOds } from "./ods.js";
import { readXls } from "./xls.js";
import { readXlsb } from "./xlsb.js";
import { readXlsx } from "./xlsx.js";

/** Reads a sheet-kind format and returns its handle. */
export function openSheetFormat(format: string, bytes: Uint8Array, deps: OpenDeps, cf?: CompoundFile, pkg?: OpcPackage): SheetHandle {
  // Package formats need the OPC package, xls the compound file, CSV/TSV only bytes
  let wb: WorkbookModel;
  switch (format) {
    case "xlsx": if (!pkg) throw new UnsupportedFormatError(format); wb = readXlsx(pkg); break;
    case "xlsb": if (!pkg) throw new UnsupportedFormatError(format); wb = readXlsb(pkg); break;
    case "ods": if (!pkg) throw new UnsupportedFormatError(format); wb = readOds(pkg); break;
    case "xls": if (!cf) throw new UnsupportedFormatError(format, true); wb = readXls(cf, deps.password); break;
    case "csv": case "tsv": wb = readCsv(format, bytes, deps.limits.maxCellWindow * 100); break;
    default: throw new UnsupportedFormatError(format);
  }
  // The sheet handle applies the window and search limits
  return createSheetHandle(wb, { limits: deps.limits, encrypted: deps.encrypted });
}
