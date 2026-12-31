import { generateJSON, type JSONContent } from '@tiptap/react'
import StarterKit from '@tiptap/starter-kit'
import Image from '@tiptap/extension-image'
import TextAlign from '@tiptap/extension-text-align'
import mammoth from 'mammoth/mammoth.browser.min.js'
import DOMPurify from 'dompurify'
import {
  Document,
  Paragraph,
  TextRun,
  HeadingLevel,
  AlignmentType,
  Packer,
  ImageRun,
  ExternalHyperlink,
} from 'docx'

export const extensions = [
  StarterKit.configure({ link: { openOnClick: false }, undoRedo: false }),
  Image.configure({ allowBase64: true, inline: true }),
  TextAlign.configure({ types: ['heading', 'paragraph'] }),
]
export function blank(): JSONContent {
  return { type: 'doc', content: [{ type: 'paragraph' }] }
}

export function cleanHTML(html: string) {
  const body = DOMPurify.sanitize(html, {
    RETURN_DOM: true,
    ALLOWED_TAGS: [
      'p',
      'br',
      'strong',
      'b',
      'em',
      'i',
      'u',
      's',
      'del',
      'h1',
      'h2',
      'h3',
      'h4',
      'h5',
      'h6',
      'a',
      'ul',
      'ol',
      'li',
      'blockquote',
      'img',
      'table',
      'tr',
      'td',
      'th',
      'tbody',
    ],
    ALLOWED_ATTR: ['href', 'src', 'alt'],
  })
  if (!body) return ''
  body.querySelectorAll('img').forEach((img) => {
    if (!/^data:image\/(png|jpeg);base64,/i.test(img.src)) img.remove()
  })
  body.querySelectorAll('tr').forEach((tr) => {
    const p = document.createElement('p')
    p.textContent = Array.from(tr.children)
      .map((el) => el.textContent)
      .join('　')
    tr.replaceWith(p)
  })
  return body.innerHTML
}
export async function open(arrayBuffer: ArrayBuffer) {
  const result = await mammoth.convertToHtml(
    { arrayBuffer },
    {
      includeEmbeddedStyleMap: false,
      externalFileAccess: false,
      ignoreEmptyParagraphs: false,
      styleMap: ['u => u', 'strike => s'],
    },
  )
  return generateJSON(cleanHTML(result.value), extensions)
}
const headings = [
  HeadingLevel.HEADING_1,
  HeadingLevel.HEADING_2,
  HeadingLevel.HEADING_3,
  HeadingLevel.HEADING_4,
  HeadingLevel.HEADING_5,
  HeadingLevel.HEADING_6,
]
async function inline(node: JSONContent) {
  if (node.type === 'hardBreak') return new TextRun({ break: 1 })
  if (node.type === 'image') {
    const src: string = node.attrs?.src
    if (!/^data:image\/(png|jpeg);base64,/i.test(src)) throw Error('仅支持嵌入 PNG 或 JPEG 图片')
    const img = new window.Image()
    img.src = src
    await img.decode()
    const width = Math.min(img.naturalWidth, 590)
    return new ImageRun({
      data: Uint8Array.from(atob(src.split(',')[1]), (ch) => ch.charCodeAt(0)),
      type: src.includes('png;') ? 'png' : 'jpg',
      transformation: { width, height: Math.round((width * img.naturalHeight) / img.naturalWidth) },
    })
  }
  const mark = (type: string) => node.marks?.find((m) => m.type === type)
  const link = mark('link')?.attrs?.href
  const run = new TextRun({
    text: node.text ?? '',
    bold: !!mark('bold'),
    italics: !!mark('italic'),
    strike: !!mark('strike'),
    underline: mark('underline') || link ? {} : undefined,
  })
  return link && /^(https?:|mailto:)/i.test(link)
    ? new ExternalHyperlink({ link, children: [run] })
    : run
}
export async function save(value: JSONContent) {
  const paragraphs: Paragraph[] = []
  async function visit(node: JSONContent, depth = 0, list?: string) {
    if (['paragraph', 'heading', 'codeBlock'].includes(node.type!)) {
      const align = node.attrs?.textAlign
      const children = await Promise.all((node.content ?? []).map(inline))
      paragraphs.push(
        new Paragraph({
          children,
          alignment:
            align === 'center'
              ? AlignmentType.CENTER
              : align === 'right'
                ? AlignmentType.RIGHT
                : align === 'justify'
                  ? AlignmentType.JUSTIFIED
                  : AlignmentType.LEFT,
          heading: node.type === 'heading' ? headings[node.attrs?.level - 1] : undefined,
          bullet: list === 'bulletList' ? { level: Math.min(depth, 8) } : undefined,
          numbering:
            list === 'orderedList' ? { reference: 'decimal', level: Math.min(depth, 8) } : undefined,
        }),
      )
      return
    }
    const isList = node.type === 'orderedList' || node.type === 'bulletList'
    for (const [i, child] of (node.content ?? []).entries()) {
      await visit(
        child,
        depth + Number(node.type === 'listItem' && child.type?.endsWith('List') === true),
        isList ? node.type : i === 0 ? list : undefined,
      )
    }
  }
  await visit(value)
  const doc = new Document({
    numbering: {
      config: [
        {
          reference: 'decimal',
          levels: Array.from({ length: 9 }, (_, level) => ({
            level,
            format: 'decimal' as const,
            text: '%' + (level + 1) + '.',
            style: { paragraph: { indent: { left: 720 * (level + 1), hanging: 360 } } },
          })),
        },
      ],
    },
    sections: [{ children: paragraphs }],
  })
  return Packer.toBlob(doc)
}
