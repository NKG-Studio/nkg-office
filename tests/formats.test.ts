// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { PDFDocument } from 'pdf-lib'
import * as book from '../src/book'
import * as deck from '../src/deck'
import * as paper from '../src/paper'
import * as word from '../src/document'
import { calculator, column, position } from '../src/formula'

async function data(blob: Blob) {
  if (blob.arrayBuffer) return blob.arrayBuffer()
  return new Promise<ArrayBuffer>((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as ArrayBuffer)
    reader.onerror = reject
    reader.readAsArrayBuffer(blob)
  })
}
describe('表格', () => {
  it('地址换算和公式边界', () => {
    expect(position(column(16384) + 1048576)).toEqual({ x: 16384, y: 1048576 })
    expect(() => position('XFE1')).toThrow()
    const read = calculator({
      A1: { raw: '2' },
      A2: { raw: '4' },
      A3: { raw: '=A4' },
      A4: { raw: '=A3' },
      B1: { raw: '=(A1+AVERAGE(A1:A2))*3' },
      B2: { raw: '=1/0' },
      B3: { raw: '=COUNT(A1:A2)' },
      B4: { raw: '=SUM(A1:XFD999999)' },
    })
    expect(read('B1')).toBe('15')
    expect(read('A3')).toBe('#CYCLE!')
    expect(read('B2')).toBe('#DIV/0!')
    expect(read('B3')).toBe('2')
    expect(read('B4')).toBe('#LIMIT!')
  })
  it('XLSX 多工作表、样式和重新计算', async () => {
    const b = book.blank()
    b.sheets[0].cells = { A1: { raw: '20', bold: true, fill: '#ffaa33' }, B2: { raw: '=SUM(A1:A2)' } }
    b.sheets.push({ name: '明细', cells: { C3: { raw: '0001' }, C4: { raw: "'=1+2" } } })
    const result = await book.open(await data(await book.save(b)))
    expect(result.sheets[0].cells.A1).toMatchObject(b.sheets[0].cells.A1)
    expect(result.sheets[1].cells.C3.raw).toBe('0001')
    expect(calculator(result.sheets[1].cells)('C4')).toBe('=1+2')
    result.sheets[0].cells.A1.raw = '42'
    const after = await book.open(await data(await book.save(result)))
    expect(after.sheets[0].cells.B2).toMatchObject({ raw: '=SUM(A1:A2)', cached: '42' })
  })
})
it('PPTX 文字、位置、样式、背景和顺序', async () => {
  const d = deck.blank()
  d.slides[0].shapes[0].text = '季度回顾 & 计划'
  d.slides.push({ background: '#ffedcd', shapes: [deck.box('第二页', 20, 32)] })
  const after = await deck.open(await data(await deck.save(d)))
  expect(after.slides).toHaveLength(2)
  expect(after.slides[0].shapes[0].text).toBe('季度回顾 & 计划')
  expect(after.slides[1].background.toLowerCase()).toBe('#ffedcd')
  expect(after.slides[1].shapes[0]).toMatchObject({ y: 20, size: 32, text: '第二页' })
})
it('合并 PDF 后保留各页尺寸和旋转角度', async () => {
  const b = await paper.blank()
  const doc = await PDFDocument.create()
  doc.addPage([330, 450])
  b.files.push((await doc.save()).slice().buffer)
  b.pages.unshift({ source: 1, index: 0, rotation: 90 })
  const out = await PDFDocument.load(await data(await paper.save(b)))
  expect(out.getPageCount()).toBe(2)
  expect(out.getPage(0).getWidth()).toBe(330)
  expect(out.getPage(0).getRotation().angle).toBe(90)
  expect(out.getPage(1).getRotation().angle).toBe(0)
})
it('DOCX 标题、中文及加粗', async () => {
  const doc = word.blank()
  doc.content = [
    { type: 'heading', attrs: { level: 1 }, content: [{ type: 'text', text: '项目报告' }] },
    { type: 'paragraph', content: [{ type: 'text', text: '重点', marks: [{ type: 'bold' }] }] },
  ]
  const out = await word.open(await data(await word.save(doc)))
  expect(out.content?.[0].type).toBe('heading')
  expect(out.content?.[0].content?.[0].text).toBe('项目报告')
  expect(out.content?.[1].content?.[0].marks?.[0].type).toBe('bold')
})
it('清除外链图片和脚本', () => {
  expect(word.cleanHTML('<p>正常</p><img src="https://example.org/a"><script>alert(1)</script>')).toBe(
    '<p>正常</p>',
  )
})
