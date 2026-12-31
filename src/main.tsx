import { lazy, Suspense, useState, useRef, useEffect, useCallback, type ComponentType } from 'react'
import { createRoot } from 'react-dom/client'
import { createStore, promisifyRequest, get, setMany, delMany } from 'idb-keyval'
import {
  ArrowLeft,
  ArrowUpRight,
  BookOpen,
  Download,
  FileText,
  Files,
  FolderOpen,
  House,
  Presentation,
  Redo2,
  Save,
  Sheet as Table,
  Trash2,
  Undo2,
  UploadCloud,
  X,
} from 'lucide-react'
import { Backdrop, Button, Dialog, LiquidPanel, NavItem, Panel, ScrollArea, Search } from '../ui'
import { Tool } from './common'
import { download, type Kind, type Props, type Types } from './model'
import './app.css'

const formats = {
  xlsx: { name: '表格', icon: Table, load: () => import('./book'), view: lazy(() => import('./Sheet')) },
  pptx: {
    name: '演示文稿',
    icon: Presentation,
    load: () => import('./deck'),
    view: lazy(() => import('./Slides')),
  },
  pdf: { name: 'PDF', icon: Files, load: () => import('./paper'), view: lazy(() => import('./Pdf')) },
  docx: {
    name: 'Word 文档',
    icon: FileText,
    load: () => import('./document'),
    view: lazy(() => import('./Word')),
  },
}
const kinds = Object.keys(formats) as Kind[]
const accept = kinds.map((k) => '.' + k).join(',')
type Data = Types[Kind]
type Draft = { id: string; name: string; kind: Kind; value: Data; time: number; imported: boolean }
type Summary = Omit<Draft, 'value'>
type Session = Draft & { past: Data[]; future: Data[]; dirty: boolean; key: number }
let db: ReturnType<typeof createStore>
const store = () => (db ??= createStore('nkg-office', 'drafts'))
const title = (d: Summary) => (d.name.trim() || '未命名') + '.' + d.kind

function App() {
  const [session, edit] = useState<Session>()
  const [home, setHome] = useState(true)
  const [drafts, list] = useState<Summary[]>([])
  const [query, search] = useState('')
  const [help, showHelp] = useState(false)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState('')
  const [drag, highlight] = useState(false)
  const file = useRef<HTMLInputElement>(null)
  const report = useCallback((e: unknown) => setError(e instanceof Error ? e.message : String(e)), [])
  useEffect(() => {
    async function summaries() {
      const data = await store()<Summary[]>('readonly', (db) =>
        promisifyRequest(db.getAll(IDBKeyRange.bound('info:', 'info;'))),
      )
      list(data.sort((a, b) => b.time - a.time))
    }
    summaries().catch(() => report('无法读取本机草稿，请使用文件导出。'))
  }, [report])
  async function run(message: string, fn: () => Promise<void>) {
    if (busy) return
    setBusy(message)
    setError('')
    try {
      await fn()
    } catch (e) {
      report(message + '失败。' + (e instanceof Error ? e.message : String(e)))
    } finally {
      setBusy('')
    }
  }
  function activate(d: Draft) {
    if (session?.dirty && !confirm('当前文档尚未保存，继续将丢弃更改。确定继续？')) return
    edit({ ...d, past: [], future: [], dirty: false, key: Date.now() })
    setHome(false)
    setError('')
  }
  function start(kind: Kind, f?: File) {
    void run(f ? '打开文件' : '新建文档', async () => {
      const codec = await formats[kind].load()
      const value = f ? await codec.open(await f.arrayBuffer()) : await codec.blank()
      activate({
        kind,
        value,
        id: crypto.randomUUID(),
        name: f ? f.name.replace(/\.[^.]+$/, '') : '未命名' + formats[kind].name,
        time: Date.now(),
        imported: !!f,
      })
    })
  }
  function openFile(f?: File) {
    if (!f) return
    const k = kinds.find((k) => f.name.toLowerCase().endsWith('.' + k))
    if (!k) return report('请选择 XLSX、PPTX、PDF 或 DOCX 文件。')
    start(k, f)
  }
  function save() {
    if (!session) return
    const { id, kind, name, value, imported } = session
    const draft = { id, kind, name, imported, time: Date.now() }
    void run('保存草稿', async () => {
      await setMany(
        [
          ['info:' + id, draft],
          [id, value],
        ],
        store(),
      )
      list((old) => [draft, ...old.filter((d) => d.id !== id)])
      edit({ ...session, time: draft.time, dirty: false })
    })
  }
  function exportFile() {
    if (!session) return
    if (
      session.imported &&
      !confirm('仅导出支持的内容。复杂排版、图表、动画、表单或签名可能丢失。请保留原件，并另存副本。')
    )
      return
    void run('导出文件', async () => {
      const codec = await formats[session.kind].load()
      const encode = codec.save as (v: Data) => Promise<Blob>
      download(title(session), await encode(session.value))
    })
  }
  function change(value: Data) {
    edit((s) => s && { ...s, value, past: [...s.past.slice(-49), s.value], future: [], dirty: true })
  }
  function history(redo = false) {
    edit((s) => {
      if (!s) return s
      const source = redo ? s.future : s.past
      if (!source.length) return s
      const value = source[source.length - 1]
      return {
        ...s,
        value,
        dirty: true,
        ...(redo
          ? { past: [...s.past, s.value], future: source.slice(0, -1) }
          : { future: [...s.future, s.value], past: source.slice(0, -1) }),
      }
    })
  }
  useEffect(() => {
    function unload(e: BeforeUnloadEvent) {
      if (session?.dirty) {
        e.preventDefault()
        e.returnValue = true
      }
    }
    function keys(e: KeyboardEvent) {
      if (busy || help || !(e.ctrlKey || e.metaKey) || e.isComposing) return
      const k = e.key.toLowerCase()
      if (k === 'o') {
        e.preventDefault()
        file.current?.click()
        return
      }
      if (!session || home) return
      if (k === 's') {
        e.preventDefault()
        if (e.shiftKey) exportFile()
        else save()
      }
      if ((k === 'y' || k === 'z') && (e.target as HTMLElement)?.id !== 'filename') {
        e.preventDefault()
        history(k === 'y' || e.shiftKey)
      }
    }
    window.addEventListener('beforeunload', unload)
    window.addEventListener('keydown', keys)
    return () => {
      window.removeEventListener('beforeunload', unload)
      window.removeEventListener('keydown', keys)
    }
  })
  const found = drafts.filter((d) => title(d).toLowerCase().includes(query.toLowerCase().trim()))
  const Editor = session && (formats[session.kind].view as ComponentType<Props<Data>>)
  const Icon = session && formats[session.kind].icon
  const saved = drafts.some((d) => d.id === session?.id) && !session?.dirty
  return (
    <Backdrop
      className="app"
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes('Files')) {
          e.preventDefault()
          highlight(true)
        }
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node)) highlight(false)
      }}
      onDrop={(e) => {
        e.preventDefault()
        highlight(false)
        openFile(e.dataTransfer.files[0])
      }}
    >
      <input
        ref={file}
        type="file"
        hidden
        accept={accept}
        onChange={(e) => {
          openFile(e.target.files?.[0])
          e.target.value = ''
        }}
      />
      <LiquidPanel inert={!!busy} className="top">
        <img width="29" height="29" src="./nk.webp" alt="NKG" />
        <strong>NKG Office</strong>
        <span className="divider" />
        <NavItem active={home} onClick={() => setHome(true)} aria-label="工作台">
          <House />
          <span>工作台</span>
        </NavItem>
        {session && Icon && (
          <NavItem active={!home} onClick={() => setHome(false)}>
            <Icon />
            <span>
              {title(session)}
              {session.dirty ? ' *' : ''}
            </span>
          </NavItem>
        )}
        <Tool className="push" title="使用帮助" onClick={() => showHelp(true)}>
          <BookOpen />
        </Tool>
      </LiquidPanel>
      {error && (
        <Panel role="alert" className="line alert">
          {error}
          <Tool className="push" title="关闭提示" onClick={() => setError('')}>
            <X />
          </Tool>
        </Panel>
      )}
      {home || !session || !Editor ? (
        <ScrollArea className="home" aria-label="工作台" inert={!!busy}>
          <section>
            <div className="line">
              <h1>新建文件</h1>
              <Button className="push open" variant="primary" onClick={() => file.current?.click()}>
                <FolderOpen />
                打开文件
              </Button>
            </div>
            <div className="cards">
              {kinds.map((k) => {
                const { name, icon: Mark } = formats[k]
                return (
                  <Panel key={k} className={'card ' + k}>
                    <button onClick={() => start(k)}>
                      <div className="art">
                        <div className="page">
                          <i />
                          <i />
                          <i />
                          <i />
                        </div>
                        <Mark />
                      </div>
                      <div className="line">
                        <b>{name}</b>
                        <ArrowUpRight className="push" />
                      </div>
                      <small>.{k}</small>
                    </button>
                  </Panel>
                )
              })}
            </div>
            <button className="drop" onClick={() => file.current?.click()}>
              <UploadCloud />
              拖入文件打开，内容仅在本机处理
            </button>
            <div className="line">
              <h2>本机草稿</h2>
              <Search
                className="filter"
                placeholder="搜索文件名"
                value={query}
                onChange={(e) => search(e.target.value)}
              />
            </div>
            <Panel className="recent">
              {!found.length && (
                <div className="empty">
                  {query ? '没有匹配的草稿' : '编辑时按 Ctrl + S，在此浏览器保存草稿'}
                </div>
              )}
              {found.map((d) => {
                const Mark = formats[d.kind].icon
                return (
                  <div className="line entry" key={d.id}>
                    <Button
                      variant="ghost"
                      className={'grow ' + d.kind}
                      onClick={() =>
                        run('读取草稿', async () => {
                          const value = await get<Data>(d.id, store())
                          if (!value) throw Error('草稿已被删除，请刷新工作台')
                          activate({ ...d, value })
                        })
                      }
                    >
                      <Mark />
                      <span>{title(d)}</span>
                    </Button>
                    <small>{new Date(d.time).toLocaleString('zh-CN')}</small>
                    <Tool
                      title="删除草稿"
                      onClick={() => {
                        if (confirm('从此浏览器删除 ' + title(d) + ' 的草稿？'))
                          void run('删除草稿', async () => {
                            await delMany([d.id, 'info:' + d.id], store())
                            list(drafts.filter((item) => item.id !== d.id))
                          })
                      }}
                    >
                      <Trash2 />
                    </Tool>
                  </div>
                )
              })}
            </Panel>
          </section>
        </ScrollArea>
      ) : (
        <Panel className="editor" inert={!!busy} key={session.key}>
          <div className="tools filebar">
            <Tool title="返回工作台" onClick={() => setHome(true)}>
              <ArrowLeft />
            </Tool>
            <input
              id="filename"
              aria-label="文件名"
              value={session.name}
              onChange={(e) => edit({ ...session, name: e.target.value, dirty: true })}
            />
            <small>.{session.kind}</small>
            <Tool title="撤销 Ctrl+Z" disabled={!session.past.length} onClick={() => history()}>
              <Undo2 />
            </Tool>
            <Tool title="重做 Ctrl+Y" disabled={!session.future.length} onClick={() => history(true)}>
              <Redo2 />
            </Tool>
            <Button className="push" title="保存到此浏览器 Ctrl+S" onClick={save}>
              <Save />
              {saved ? '已保存' : '保存草稿'}
            </Button>
            <Button variant="primary" title="导出文件 Ctrl+Shift+S" onClick={exportFile}>
              <Download />
              导出
            </Button>
          </div>
          <Suspense fallback={<div className="empty">加载编辑器…</div>}>
            <Editor value={session.value} change={change} report={report} />
          </Suspense>
        </Panel>
      )}
      <Dialog open={help} title="使用 NKG Office" onClose={() => showHelp(false)}>
        <div className="guide">
          <p>
            Ctrl + O 打开文件，Ctrl + S 将草稿存到此浏览器，清理站点数据会删除草稿。Ctrl + Shift + S
            下载副本。Ctrl + Z 撤销，Ctrl + Y 重做。
          </p>
          <p>
            表格 · 双击单元格或按 F2
            编辑，在公式栏输入四则运算、SUM、AVERAGE、COUNT、MIN、MAX。支持从其他表格粘贴多行数据。
          </p>
          <p>演示 · 选中对象后拖动上方手柄移动，拖右下角缩放。放映时用方向键翻页，Esc 退出。</p>
          <p>
            PDF ·
            可整理和提取页面，使用画笔在页面上书写。导出的笔迹会固定到页面。不支持加密文件或修改原有文字。
          </p>
          <p>Word · 支持段落、标题、列表、常用文字格式和 PNG、JPEG 图片。</p>
          <p>仅支持基础格式。复杂样式、母版、图表、公式结果、签名等可能改变或丢失，请保留原件。</p>
        </div>
      </Dialog>
      {(busy || drag) && (
        <div className="overlay" role="status">
          {busy ? busy + '…' : '松开以打开文件'}
        </div>
      )}
    </Backdrop>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
