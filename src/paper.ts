import { PDFDocument, degrees, rgb, type PDFPage } from 'pdf-lib'
import type { Paper, Page, Point } from './model'

// Coordinates are fractions of the visible crop box before user rotations.
export function rotate({ x, y }: Point, degrees: number): Point {
  switch (((degrees % 360) + 360) % 360) {
    case 90:
      return { x: 1 - y, y: x }
    case 180:
      return { x: 1 - x, y: 1 - y }
    case 270:
      return { x: y, y: 1 - x }
    default:
      return { x, y }
  }
}
function flatten(page: PDFPage, item: Page) {
  const crop = page.getCropBox()
  function pdfPoint(point: Point) {
    const { x, y } = rotate(point, -page.getRotation().angle)
    return { x: crop.x + x * crop.width, y: crop.y + (1 - y) * crop.height }
  }
  for (const stroke of item.ink ?? []) {
    const n = parseInt(stroke.color.slice(1), 16)
    const color = rgb((n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255)
    const thickness = Math.min(crop.width, crop.height) / 300
    let start = pdfPoint(stroke.points[0])
    for (const point of stroke.points.slice(1)) {
      const end = pdfPoint(point)
      page.drawLine({ start, end, color, thickness, lineCap: 1 })
      start = end
    }
  }
}
export async function blank(): Promise<Paper> {
  const doc = await PDFDocument.create()
  doc.addPage()
  return open((await doc.save()).slice().buffer)
}
export async function open(buffer: ArrayBuffer): Promise<Paper> {
  const doc = await PDFDocument.load(buffer)
  if (!doc.getPageCount()) throw Error('PDF 没有页面')
  return {
    files: [buffer],
    pages: doc.getPages().map((_, index) => ({ source: 0, index, rotation: 0 })),
  }
}
export async function save({ files, pages }: Paper) {
  const out = await PDFDocument.create()
  const docs = new Map<number, PDFDocument>()
  for (const p of pages) {
    let src = docs.get(p.source)
    if (!src) {
      src = await PDFDocument.load(files[p.source])
      docs.set(p.source, src)
    }
    const [page] = await out.copyPages(src, [p.index])
    flatten(page, p)
    page.setRotation(degrees((page.getRotation().angle + p.rotation) % 360))
    out.addPage(page)
  }
  return new Blob([(await out.save()).slice().buffer], { type: 'application/pdf' })
}
