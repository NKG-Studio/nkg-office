import type { Book, Cell } from './model'
import { calculator } from './formula'
import ExcelJS from 'exceljs'

export function blank(): Book {
  return { sheets: [{ name: 'Sheet1', cells: {} }] }
}
export async function open(original: ArrayBuffer): Promise<Book> {
  const workbook = new ExcelJS.Workbook()
  await workbook.xlsx.load(original)
  const sheets = workbook.worksheets
    .filter((s) => s.state === 'visible')
    .map((s) => {
      const cells: Record<string, Cell> = {}
      s.eachRow((row) =>
        row.eachCell((c) => {
          if (c.type === ExcelJS.ValueType.Merge) return
          const fill = c.fill
          const color =
            fill?.type === 'pattern' && fill.pattern === 'solid' ? fill.fgColor?.argb : undefined
          const raw = c.formula
            ? '=' + c.formula
            : c.value instanceof Date
              ? c.value.toISOString().slice(0, 10)
              : /^[=']/.test(c.text)
                ? "'" + c.text
                : c.text
          cells[c.address] = {
            raw,
            bold: c.font?.bold,
            fill: color ? '#' + color.slice(-6) : undefined,
            cached: c.formula && c.result != null ? c.text : undefined,
          }
        }),
      )
      return { name: s.name, cells }
    })
  if (!sheets.length) throw Error('工作簿没有可见的工作表')
  return { sheets, original }
}
export async function save(book: Book) {
  const workbook = new ExcelJS.Workbook()
  if (book.original) await workbook.xlsx.load(book.original)
  workbook.calcProperties.fullCalcOnLoad = true
  for (const sheet of book.sheets) {
    const s = workbook.getWorksheet(sheet.name) ?? workbook.addWorksheet(sheet.name)
    const calc = calculator(sheet.cells)
    for (const [address, cell] of Object.entries(sheet.cells)) {
      const c = s.getCell(address),
        raw = cell.raw
      if (raw.startsWith('=')) {
        const result = Number(calc(address))
        if (c.formula !== raw.slice(1) || Number.isFinite(result))
          c.value = { formula: raw.slice(1), result: Number.isFinite(result) ? result : undefined }
      } else if (raw.startsWith("'")) {
        if (c.formula || c.text !== raw.slice(1)) c.value = raw.slice(1)
      } else if (
        c.formula ||
        raw !== (c.value instanceof Date ? c.value.toISOString().slice(0, 10) : c.text)
      ) {
        c.value = !raw
          ? null
          : /^-?(0|[1-9]\d*)(\.\d+)?$/.test(raw) && raw.length <= 15
            ? Number(raw)
            : raw
      }
      if (cell.bold !== undefined) c.font = { ...c.font, bold: cell.bold }
      if (cell.fill !== undefined)
        c.fill = cell.fill
          ? { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF' + cell.fill.slice(1) } }
          : { type: 'pattern', pattern: 'none' }
    }
  }
  return new Blob([await workbook.xlsx.writeBuffer()], {
    type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  })
}
