import JSZip from 'jszip'
import PptxGenJS from 'pptxgenjs'
import type { Deck, Shape, Slide } from './model'

// Store all geometry as percentages of the slide, font sizes as points at 7.5" high.
export function box(text = '', y = 38, size = 26): Shape {
  return { text, x: 9, y, w: 82, h: 20, size, color: '#183253', bold: size >= 36 }
}
export function titleSlide(): Slide {
  return { background: '#ffffff', shapes: [box('', 32, 42), { ...box('', 54, 21), color: '#64748b' }] }
}
export function blank(): Deck {
  return { ratio: 16 / 9, slides: [titleSlide()] }
}
function all(root: Document | Element, name: string) {
  return Array.from(root.getElementsByTagNameNS('*', name))
}
function first(root: Document | Element | undefined, name: string) {
  return root && all(root, name)[0]
}
function color(el?: Element) {
  const rgb = first(first(el, 'solidFill'), 'srgbClr')?.getAttribute('val')
  return rgb && /^[a-f\d]{6}$/i.test(rgb) ? '#' + rgb : undefined
}
function target(path: string, rel: string) {
  return new URL(rel, 'https://local/' + path).pathname.slice(1)
}
export async function open(buffer: ArrayBuffer): Promise<Deck> {
  const zip = await JSZip.loadAsync(buffer)
  async function xml(path: string) {
    const text = await zip.file(path)?.async('string')
    if (!text || text.includes('<!DOCTYPE')) throw Error('PPTX 结构不完整')
    const doc = new DOMParser().parseFromString(text, 'application/xml')
    if (first(doc, 'parsererror')) throw Error('演示文稿 XML 无效')
    return doc
  }
  async function links(path: string) {
    const relations = new Map<string, string>()
    const file = path.replace(/([^/]+)$/, '_rels/$1.rels')
    if (zip.file(file))
      for (const r of all(await xml(file), 'Relationship')) {
        if (r.getAttribute('TargetMode') !== 'External')
          relations.set(r.getAttribute('Id')!, target(path, r.getAttribute('Target')!))
      }
    return relations
  }
  const main = 'ppt/presentation.xml',
    doc = await xml(main),
    rels = await links(main)
  const dim = first(doc, 'sldSz'),
    width = Number(dim?.getAttribute('cx')) || 12192000,
    height = Number(dim?.getAttribute('cy')) || 6858000
  const slides: Slide[] = []
  for (const id of all(doc, 'sldId')) {
    const path = rels.get(id.getAttribute('r:id')!)!
    const slide = await xml(path),
      media = await links(path)
    const shapes: Shape[] = []
    for (const node of Array.from(slide.getElementsByTagName('*'))) {
      if (!['sp', 'pic'].includes(node.localName)) continue
      const transform = first(node, 'xfrm'),
        off = first(transform, 'off'),
        ext = first(transform, 'ext')
      const text = all(node, 'p')
        .map((p) =>
          all(p, 't')
            .map((t) => t.textContent)
            .join(''),
        )
        .join('\n')
      const style = first(node, 'rPr') ?? first(node, 'defRPr')
      const item = box(text, 10 + shapes.length * 24, shapes.length ? 22 : 36)
      if (off && ext) {
        item.x = (Number(off.getAttribute('x')) / width) * 100
        item.y = (Number(off.getAttribute('y')) / height) * 100
        item.w = (Number(ext.getAttribute('cx')) / width) * 100
        item.h = (Number(ext.getAttribute('cy')) / height) * 100
      }
      item.fill = color(first(node, 'spPr'))
      item.color = color(style) ?? item.color
      item.bold = style ? style.getAttribute('b') === '1' : item.bold
      item.size = ((Number(style?.getAttribute('sz')) / 100) * 6858000) / height || item.size
      const pic = media.get(first(node, 'blip')?.getAttribute('r:embed') ?? '')
      if (pic && /\.(png|jpe?g)$/i.test(pic) && zip.file(pic)) {
        item.image =
          'data:image/' +
          (/png$/i.test(pic) ? 'png' : 'jpeg') +
          ';base64,' +
          (await zip.file(pic)!.async('base64'))
      }
      if (text || item.image || item.fill || first(node, 'txBody')) shapes.push(item)
    }
    slides.push({ background: color(first(slide, 'bg')) ?? '#ffffff', shapes })
  }
  if (!slides.length) throw Error('未找到幻灯片')
  return { ratio: width / height, slides }
}
export async function save(deck: Deck) {
  const ppt = new PptxGenJS(),
    height = 7.5,
    width = deck.ratio * height
  ppt.defineLayout({ name: 'NKG', width, height })
  ppt.layout = 'NKG'
  for (const slide of deck.slides) {
    const page = ppt.addSlide()
    page.background = { color: slide.background.slice(1) }
    for (const s of slide.shapes) {
      const rect = {
        x: (s.x * width) / 100,
        y: (s.y * height) / 100,
        w: (s.w * width) / 100,
        h: (s.h * height) / 100,
      }
      if (s.image) page.addImage({ ...rect, data: s.image })
      else
        page.addText(s.text, {
          ...rect,
          color: s.color.slice(1),
          fontSize: s.size,
          bold: s.bold,
          fontFace: 'Microsoft YaHei',
          margin: 0,
          valign: 'top',
          fill: s.fill ? { color: s.fill.slice(1) } : undefined,
        })
    }
  }
  return new Blob([(await ppt.write({ outputType: 'arraybuffer' })) as ArrayBuffer], {
    type: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  })
}
