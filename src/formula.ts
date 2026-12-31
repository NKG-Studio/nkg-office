import type { Cell } from './model'
export function column(n: number): string {
  return (n > 26 ? column(Math.floor((n - 1) / 26)) : '') + String.fromCharCode(65 + ((n - 1) % 26))
}
export function position(address: string) {
  const match = /^([A-Z]{1,3})([1-9]\d*)$/.exec(address)
  if (!match) throw Error('#REF!')
  const x = [...match[1]].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0),
    y = Number(match[2])
  if (x > 16384 || y > 1048576) throw Error('#REF!')
  return { x, y }
}

// Parse only arithmetic and explicit aggregate functions. Never run workbook code.
export function calculator(cells: Record<string, Cell>) {
  const busy = new Set<string>(),
    cache = new Map<string, number>()
  let budget = 0
  function number(address: string): number {
    if (--budget < 0 || busy.size > 150) throw Error('#LIMIT!')
    if (cache.has(address)) return cache.get(address)!
    if (busy.has(address)) throw Error('#CYCLE!')
    const raw = cells[address]?.raw ?? ''
    if (!raw.startsWith('=')) return Number(raw)
    busy.add(address)
    try {
      const tokens =
        raw
          .slice(1)
          .toUpperCase()
          .replaceAll('$', '')
          .match(/\d*\.?\d+(?:E[+-]?\d+)?|[A-Z]+\d*|\S/g) ?? []
      let i = 0
      function take(t: string) {
        if (tokens[i] !== t) return false
        i++
        return true
      }
      function expect(t: string) {
        if (!take(t)) throw Error('#ERROR!')
      }
      function atom(): number {
        if (take('-')) return -atom()
        if (take('+')) return atom()
        if (take('(')) {
          const v = expr()
          expect(')')
          return v
        }
        const t = tokens[i++]
        if (!t) throw Error('#ERROR!')
        if (!isNaN(Number(t))) return Number(t)
        if (!take('(')) {
          position(t)
          return number(t)
        }
        if (!['SUM', 'AVERAGE', 'COUNT', 'MIN', 'MAX'].includes(t)) throw Error('#NAME?')
        const values: number[] = []
        do {
          if (tokens[i + 1] === ':') {
            const a = position(tokens[i]),
              b = position(tokens[i + 2])
            if ((Math.abs(a.x - b.x) + 1) * (Math.abs(a.y - b.y) + 1) > budget) throw Error('#LIMIT!')
            i += 3
            for (let y = Math.min(a.y, b.y); y <= Math.max(a.y, b.y); y++) {
              for (let x = Math.min(a.x, b.x); x <= Math.max(a.x, b.x); x++) {
                const id = column(x) + y,
                  v = number(id)
                if (cells[id]?.raw.trim() && Number.isFinite(v)) values.push(v)
              }
            }
          } else values.push(expr())
        } while (take(','))
        expect(')')
        const sum = values.reduce((a, b) => a + b, 0)
        switch (t) {
          case 'COUNT':
            return values.length
          case 'AVERAGE':
            return sum / values.length
          case 'MIN':
            return values.length ? values.reduce((a, b) => Math.min(a, b)) : 0
          case 'MAX':
            return values.length ? values.reduce((a, b) => Math.max(a, b)) : 0
          default:
            return sum
        }
      }
      function product() {
        let n = atom()
        while (true) {
          if (take('*')) n *= atom()
          else if (take('/')) {
            const d = atom()
            if (!d) throw Error('#DIV/0!')
            n /= d
          } else return n
        }
      }
      function expr() {
        let n = product()
        while (true) {
          if (take('+')) n += product()
          else if (take('-')) n -= product()
          else return n
        }
      }
      const result = expr()
      if (i !== tokens.length || !Number.isFinite(result)) throw Error('#VALUE!')
      cache.set(address, result)
      return result
    } finally {
      busy.delete(address)
    }
  }
  return (id: string) => {
    const cell = cells[id]
    if (!cell?.raw.startsWith('=')) return cell?.raw.replace(/^'/, '') ?? ''
    budget = 100000
    try {
      return String(Number(number(id).toPrecision(15)))
    } catch (e) {
      const error = e instanceof Error ? e.message : '#ERROR!'
      return ['#NAME?', '#REF!', '#ERROR!'].includes(error) ? (cell.cached ?? error) : error
    }
  }
}
