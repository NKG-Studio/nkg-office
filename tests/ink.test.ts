import { it, expect } from 'vitest'
import { getDocument, OPS } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { blank, save, rotate } from '../src/paper'

it('批注旋转可逆，导出页面包含绘制指令', async () => {
  const point = { x: 0.25, y: 0.5 }
  for (const angle of [0, 90, 180, 270]) {
    expect(rotate(rotate(point, angle), -angle)).toEqual(point)
  }
  const file = await blank()
  file.pages[0].rotation = 90
  file.pages[0].ink = [{ color: '#ff0000', points: [point, { x: 0.75, y: 0.75 }] }]
  const task = getDocument({ data: await (await save(file)).arrayBuffer() })
  try {
    const page = await (await task.promise).getPage(1)
    expect(page.rotate).toBe(90)
    const ops = await page.getOperatorList()
    expect(ops.fnArray).toContain(OPS.constructPath)
    const viewport = page.getViewport({ scale: 1 })
    const factory = (await task.promise).canvasFactory
    const surface = factory.create(viewport.width, viewport.height)
    await page.render({ canvas: surface.canvas, viewport }).promise
    // After a quarter turn the midpoint (0.5, 0.625) lands at (0.375, 0.5).
    const pixels = surface.context.getImageData(
      viewport.width * 0.375 - 2,
      viewport.height / 2 - 2,
      5,
      5,
    ).data
    expect(pixels.some((v: number, i: number) => i % 4 === 1 && v < 100)).toBe(true)
    factory.destroy(surface)
  } finally {
    await task.destroy()
  }
})
