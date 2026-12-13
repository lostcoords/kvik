/**
 * A differential fuzzer of the JIT (KVIK-61): random functions of the numeric subset, each run with the JIT on and
 * off. Both outputs must be the same, bit for bit.
 *
 *   kvik fuzz.mjs generate <seed> <count>              print a program of <count> cases
 *   kvik fuzz.mjs run <seed|random> <rounds> <count>   generate, run on and off, and compare
 *
 * `run` writes the programs to target/jit-fuzz in the current folder. On a difference, it saves the failing case alone
 * as a reproducer there and exits with 1. It also fails when fewer than 70% of the functions compiled: a fuzzer that
 * the JIT rejects tests nothing.
 */
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'

const CONSTANTS = [
  '0', '-0', '1', '-1', '2', '3', '0.5', '-1.5', '7', '31', '32', '255', '1e-7', '1e21', '2147483647', '-2147483648',
  '2147483648', '4294967295', '4294967296', 'NaN', 'Infinity', '-Infinity', '1.7976931348623157e308', '5e-324',
  '9007199254740992', '-2147483649', '0.1', '-9.5',
]
const SMALL = ['0', '1', '2', '3', '5', '-1', '0.5', '1.5']
const INDEXES = ['0', '1', '7', '8', '-1', '1.5', '-0', 'NaN', 'Infinity']
const BINARY = ['+', '-', '*', '/', '%', '**', '&', '|', '^', '<<', '>>', '>>>']
const COMPARE = ['<', '<=', '>', '>=', '===', '!==', '==', '!=']
const ASSIGN = ['=', '=', '+=', '-=', '*=', '|=', '^=']
const MATH1 = [
  'sin', 'cos', 'tan', 'exp', 'log', 'sqrt', 'abs', 'floor', 'ceil', 'round', 'trunc', 'sign', 'atan', 'asin', 'acos',
  'cbrt', 'log2', 'log10', 'expm1', 'log1p', 'sinh', 'cosh', 'tanh', 'fround',
]
const MATH2 = ['atan2', 'pow', 'imul', 'hypot']
const ARRAYS = [
  'Float64Array', 'Float32Array', 'Int32Array', 'Uint32Array', 'Int16Array', 'Uint16Array', 'Int8Array', 'Uint8Array',
  'Uint8ClampedArray',
]

/**
 * The generator of mulberry32: a float in [0, 1) at each call.
 * @param {number} seed
 * @returns {() => number}
 */
function random(seed) {
  let state = seed >>> 0
  return () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = state
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

/**
 * The source of case k: a helper, a function that may inline it, and its calls, in a block of their own.
 * @param {number} k
 * @param {() => number} r
 * @returns {string}
 */
function generateCase(k, r) {
  /** @type {<T>(list: T[]) => T} */
  const pick = (list) => list[Math.floor(r() * list.length)]

  /** The names that an expression may read, the locals it may write, the arrays, and the loop variables. */
  const scope = { reads: [], writes: [], bools: [], arrays: [], plain: [], records: [], strings: [], loops: [], helper: null, calls: [], hot: false, maybe: false }

  /**
   * A number constant, in parentheses when it is negative.
   * @param {string[]} list
   * @returns {string}
   */
  const constant = (list) => {
    const c = pick(list)
    return c.startsWith('-') ? `(${c})` : c
  }

  /**
   * An index: a loop variable, an integer of an expression, or a constant at or past the edges.
   * @param {number} depth
   * @returns {string}
   */
  const index = (depth) => {
    const roll = r()
    if (scope.loops.length && roll < 0.4) return roll < 0.25 ? pick(scope.loops) : `(${pick(scope.loops)} + 1)`
    if (scope.bools.length && r() < 0.03) return pick(scope.bools)
    if (roll < 0.6) return `(${expr(depth)} & 7)`
    if (roll < 0.75) return `(${expr(depth)} | 0)`
    return constant(INDEXES)
  }

  /**
   * A number expression.
   * @param {number} depth
   * @returns {string}
   */
  const expr = (depth) => {
    const roll = r()
    if ((scope.strings.length || nested) && r() < 0.04) {
      // a captured string, or a string read from a plain array of strings
      const name = !nested || (scope.strings.length && r() < 0.5) ? pick(scope.strings) : `ps[${pick(['0', '(p0 & 1)', '(c0 | 0)'])}]`
      return r() < 0.3 ? `${name}.length` : `${name}.charCodeAt(${r() < 0.1 ? '' : expr(depth - 1)})`
    }
    if (scope.calls.length && r() < 0.05) return `${pick(scope.calls)}(${expr(depth - 1)})`
    if (r() < 0.02) return `pair(${expr(depth - 1)}, ${expr(depth - 1)}).${pick(['s', 'd'])}`
    if (r() < 0.015) {
      const text = pick(['"ab"', '"é→"', '""', '"\\x1b[38;2;"'])
      return r() < 0.4 ? `${text}.length` : `${text}.charCodeAt(${expr(depth - 1)})`
    }
    if (depth <= 0 || roll < 0.25) {
      if (scope.bools.length && r() < 0.1) return pick(scope.bools)
      return r() < 0.6 && scope.reads.length ? pick(scope.reads) : constant(CONSTANTS)
    }
    if (roll < 0.52) return `(${expr(depth - 1)} ${pick(BINARY)} ${expr(depth - 1)})`
    if (roll < 0.57) return `(${r() < 0.85 ? '-' : pick(['!', '!!'])}${expr(depth - 1)})`
    if (roll < 0.67) return `Math.${pick(MATH1)}(${expr(depth - 1)})`
    if (roll < 0.72) return `Math.${pick(MATH2)}(${expr(depth - 1)}, ${expr(depth - 1)})`
    if (roll < 0.78) {
      const args = []
      for (let n = 1 + Math.floor(r() * 3); n > 0; n--) args.push(expr(depth - 1))
      return `Math.${pick(['min', 'max'])}(${args.join(', ')})`
    }
    if (roll < 0.8 && scope.arrays.length + scope.plain.length) return `${pick([...scope.arrays, ...scope.plain])}.length`
    if (roll < 0.83 && scope.plain.length) {
      const read = `${pick(scope.plain)}[${index(depth - 1)}]`
      return r() < 0.5 ? read : `(${read} ?? ${constant(SMALL)})`
    }
    if (roll < 0.88 && scope.arrays.length) {
      // without a default, a place past the end leaves for the interpreter
      const read = `${pick(scope.arrays)}[${index(depth - 1)}]`
      return r() < (scope.pure ? 0.5 : 0.05) ? read : `(${read} ?? ${constant(SMALL)})`
    }
    if (roll < 0.94 && scope.helper) {
      if (scope.helperDefault && r() < 0.5) return `${scope.helper}(${expr(depth - 1)})`
      const flag = scope.helperFlag ? `, ${r() < 0.7 ? pick(['true', 'false']) : cond(depth - 1)}` : ''
      return `${scope.helper}(${expr(depth - 1)}, ${expr(depth - 1)}${flag})`
    }
    if (roll < 0.97 && scope.writes.length) {
      const name = pick(scope.writes)
      const form = r()
      if (form < 0.4) return `(${name} ${pick(ASSIGN)} ${expr(depth - 1)})`
      return form < 0.8 ? `(${name}${pick(['++', '--'])})` : `(${pick(['++', '--'])}${name})`
    }
    return `(${cond(depth - 1)} ? ${expr(depth - 1)} : ${expr(depth - 1)})`
  }

  /**
   * A condition.
   * @param {number} depth
   * @returns {string}
   */
  const cond = (depth) => {
    const roll = r()
    if (depth > 0 && roll < 0.15) return `(${cond(depth - 1)} ${pick(['&&', '||'])} ${cond(depth - 1)})`
    if (scope.bools.length && roll < 0.25) return pick(scope.bools)
    if (roll < 0.3) return `(${pick(scope.reads)} ${pick(['===', '!==', '==', '!='])} ${pick(['undefined', 'null'])})`
    if (scope.strings.length && roll < 0.42) return `(${pick(scope.strings)} ${pick(['===', '!==', '===', '=='])} ${pick(['"abc"', '"xyz"', '""', '"h€llo"', '7'])})`
    if (depth > 0 && roll < 0.36) return `(!${cond(depth - 1)})`
    return `(${expr(depth)} ${pick(COMPARE)} ${expr(depth)})`
  }

  /**
   * A statement, indented by pad.
   * @param {number} depth
   * @param {string} pad
   * @returns {string}
   */
  const statement = (depth, pad) => {
    const roll = r()
    if (depth > 0 && roll < 0.15 && scope.loops.length < 2) {
      const name = scope.loops.length ? 'j' : 'i'
      // a hot outer loop compiles by itself in the first call, which the interpreter runs (OSR)
      const end = pick(scope.hot && !scope.loops.length ? ['3', '70', '130'] : ['0', '1', '3', '5'])
      const form = r()
      // a for-of loop over the plain array (in code that writes no array, which could grow it at each step), over the
      // entries of it or of the records, or over a literal of numbers, its element in the loop variable, which the
      // literal may not read yet
      const entries = r() < 0.5
      const head =
        form < 0.15 && scope.plain.length && scope.pure
          ? entries ? `const [${name}, ${name}v] of pa.entries()` : `const ${name} of pa`
          : form < 0.2 && scope.records.length
            ? `const [${name}, ${name}r] of pr.entries()`
            : form < 0.25
            ? `const ${name} of [${expr(1)}, ${constant(SMALL)}${r() < 0.5 ? `, ${expr(1)}` : ''}]`
            : `let ${name} = 0; ${name} < ${end}; ${name}++`
      const reads = head.includes('pr.entries') ? [name, `${name}r.u`, `${name}r.v`] : head.includes('pa.entries') ? [name, `${name}v`] : [name]
      scope.loops.push(name)
      scope.reads.push(...reads)
      const body = block(depth - 1, `${pad}  `, 1 + Math.floor(r() * 3))
      scope.loops.pop()
      scope.reads.length -= reads.length
      return `${pad}for (${head}) {\n${body}${pad}}\n`
    }
    if (depth > 0 && roll < 0.3) {
      const yes = block(depth - 1, `${pad}  `, 1 + Math.floor(r() * 2))
      const no = r() < 0.5 ? ` else {\n${block(depth - 1, `${pad}  `, 1)}${pad}}` : ''
      return `${pad}if (${cond(2)}) {\n${yes}${pad}}${no}\n`
    }
    if (roll < 0.4 && scope.arrays.length && !scope.pure) return `${pad}${pick([...scope.arrays, ...scope.plain])}[${index(2)}] = ${expr(3)};\n`
    if (roll < 0.42 && scope.arrays.length && !scope.pure) return `${pad}${pick(scope.arrays)}.fill(${expr(2)});\n`
    if (roll < 0.47 && scope.loops.length) return `${pad}if (${cond(1)}) ${pick(['break', 'continue'])};\n`
    // an operation outside the subset on a rare path: compiled code bails there
    if (roll < 0.48 && scope.writes.length) return `${pad}if (${cond(1)}) ${pick(scope.writes)} = ${pick(['[1, 2].length', 'String(7).length'])};\n`
    if (roll < 0.5 && scope.strings.length && scope.loops.length) return `${pad}if (${cond(1)}) ${pick(scope.strings)} = "q";\n`
    if (depth > 0 && roll < 0.53) {
      // a block's const: after the block, its value differs between the paths, and no path reads it
      const name = `t${Math.floor(r() * 1000)}`
      return `${pad}if (${cond(1)}) {\n${pad}  const ${name} = ${expr(2)};\n${pad}  ${pick(scope.writes)} += ${name};\n${pad}}\n`
    }
    if (roll < 0.545 && scope.writes.length) {
      // an object literal, destructured: values in registers
      return `${pad}{\n${pad}  const { s, d } = pair(${expr(2)}, ${expr(2)});\n${pad}  ${pick(scope.writes)} += s * d;\n${pad}}\n`
    }
    if (roll < 0.555 && scope.writes.length) {
      // an array literal, destructured with a hole and a default past its end; or a swap, which may write fields and
      // captured variables
      const [w0, w1] = [pick(scope.writes), pick(scope.writes)]
      if (r() < 0.5 && w0 !== w1) return `${pad}[${w0}, ${w1}] = [${w1}, ${w0}${r() < 0.5 ? '' : ` + ${expr(1)}`}];\n`
      return `${pad}{\n${pad}  const [s, , d = ${expr(1)}] = ${r() < 0.5 ? `two(${expr(2)}, ${expr(2)})` : `[${expr(2)}, 1]`};\n${pad}  ${w0} += s * d;\n${pad}}\n`
    }
    if (roll < 0.565 && scope.arrays.includes('t0') && !scope.pure) return `${pad}[t0, t1] = [t1, t0];\n`
    if (roll < 0.57 && scope.plain.length && scope.writes.length) {
      // a plain array, destructured: elements read with a hole and a default
      return `${pad}{\n${pad}  const [q0, , q2 = ${expr(1)}] = pa;\n${pad}  ${pick(scope.writes)} += q0 * q2;\n${pad}}\n`
    }
    if (roll < 0.575) return `${pad}${pick(scope.writes)}${pick(['++', '++', '--'])};\n`
    if (roll < 0.6 && scope.bools.length) return `${pad}${pick(scope.bools)} = ${r() < 0.4 ? pick(['true', 'false']) : cond(2)};\n`
    if (scope.maybe && r() < 0.3) return `${pad}m0 = ${r() < 0.1 ? 'undefined' : expr(3)};\n`
    return `${pad}${pick(scope.writes)} ${pick(ASSIGN)} ${expr(3)};\n`
  }

  /**
   * Count statements, indented by pad.
   * @param {number} depth
   * @param {string} pad
   * @param {number} count
   * @returns {string}
   */
  const block = (depth, pad, count) => {
    let text = ''
    for (let n = 0; n < count; n++) text += statement(depth, pad)
    return text
  }

  const kind = pick(ARRAYS)
  const captured = pick(ARRAYS)
  let source = `// case ${k}\n{\n`
  /** An object whose fields the code reads and writes, and that changes between calls. */
  const object = r() < 0.35
  /** The object has a method that reads `this`, inlined at o0.m(...) and replaced between calls. */
  const method = r() < 0.4
  const literal = () => `{ x: ${constant(CONSTANTS)}, y: ${constant(SMALL)}, f: ${pick(['true', 'false'])}, a: new Float64Array(4), p: { q: ${constant(SMALL)} }${method ? ', m(v) { return v * this.y + 1 }' : ''} }`
  if (object) source += `  let o0 = ${literal()};\n`
  /** A plain array that the code reads, sometimes with an element that is not a number, or a hole. */
  const plain = r() < 0.35
  if (plain) {
    const elements = []
    for (let n = 0; n < 8; n++) elements.push(constant(CONSTANTS))
    if (r() < 0.3) elements[Math.floor(r() * 8)] = pick(['"s"', 'undefined', 'null', 'true', '{}'])
    source += `  let pa = [${elements.join(', ')}];\n`
    if (r() < 0.1) source += '  pa[12] = 1;\n'
  }
  /** A plain array of plain objects of one shape (records), whose fields the code reads, and that changes between calls. */
  const records = r() < 0.3
  const record = () => `{ u: ${constant(CONSTANTS)}, v: ${constant(SMALL)} }`
  if (records) source += `  let pr = [${record()}, ${record()}, ${record()}];\n`
  source += `  let c0 = ${constant(SMALL)};\n  let c1 = ${constant(CONSTANTS)};\n  let cb = ${pick(['true', 'false'])};\n`
  /** The captured variables that the code writes: the helper may write c1, which the function reads. */
  const writesCaptured = r() < 0.4
  /** A captured string that the code reads, which may become another width, a rope, or a number between calls. */
  const strings = r() < 0.3
  if (strings) source += `  let cs = ${pick(['"abc"', '"h€llo"', '""', '"é".repeat(9)'])};\n`
  source += `  let t0 = new ${captured}(8);\n  for (let n = 0; n < 8; n++) t0[n] = n * 0.75 - 2;\n`
  source += `  let t1 = new ${captured}(8).fill(5);\n`
  /** A plain array of two typed arrays, whose elements the code reads and writes. */
  const nested = r() < 0.3
  if (nested) source += `  let pq = [new ${captured}(8).fill(1), new ${captured}(8).fill(2)];\n  let ps = ["abc", "xy"];\n`
  // small functions that call each other past the depth of large functions, and two that a function argument holds
  source += '  const d4 = (v) => v + 1;\n'
  for (let n = 3; n >= 0; n--) source += `  const d${n} = (v) => d${n + 1}(v) * ${n % 2 ? 2 : -1};\n`
  source += `  const sq = (v) => v * v;\n  const shift = (v) => v + c0;\n  const pair = (u, v) => ({ s: u + v, d: u - v });\n`
  source += '  const two = (u, v) => [u + v, u - v];\n'

  if (r() < 0.5) {
    scope.reads = object ? ['x', 'y', 'c0', 'c1', 'o0.x', 'o0.p.q'] : ['x', 'y', 'c0', 'c1']
    scope.arrays = r() < 0.5 ? ['t0'] : []
    scope.writes = writesCaptured && r() < 0.5 ? ['x', 'c1'] : ['x']
    /** A boolean parameter that a call may pass as a constant, and that the helper may write before it reads it. */
    const flag = r() < 0.3
    scope.bools = flag ? ['z'] : []
    const dflt = !flag && r() < 0.4 ? ` = ${constant(SMALL)}` : ''
    let body = r() < 0.3 ? block(1, '    ', 1) : ''
    if (flag && r() < 0.6) body = `    z = ${cond(1)};\n${body}`
    source += `  function h${k}(x, y${dflt}${flag ? ', z' : ''}) {\n${body}    return ${r() < 0.05 ? cond(2) : expr(3)};\n  }\n`
    scope.helper = `h${k}`
    scope.helperDefault = dflt !== ''
    scope.helperFlag = flag
    scope.bools = []
  }

  const withDefault = r() < 0.3
  /** p2 is a boolean, which later calls may pass as a number. */
  const boolArg = r() < 0.1
  scope.reads = withDefault ? ['p0', 'p1', 'p2', 'c0', 'c1', 'd'] : ['p0', 'p1', 'p2', 'c0', 'c1']
  if (boolArg) scope.reads = scope.reads.filter((name) => name !== 'p2')
  scope.bools = boolArg ? ['p2'] : []
  scope.arrays = object ? ['a', 't0', 'o0.a'] : ['a', 't0']
  // typed arrays read through an element of a plain array
  if (nested) scope.arrays.push('pq[0]', `pq[${pick(['1', '(p0 & 1)', '(c0 | 0)'])}]`)
  if (object) scope.reads.push('o0.x', 'o0.y', 'o0.p.q')
  scope.plain = plain ? ['pa'] : []
  scope.records = records ? ['pr'] : []
  if (records) scope.reads.push(`pr[${pick(['0', '2', '(p0 & 1)'])}].u`)
  scope.strings = strings ? ['cs'] : []
  /** A function argument g, which the calls change: inlined with a guard on its code. */
  const fnArg = r() < 0.3
  scope.calls = [...(fnArg ? ['g'] : []), ...(r() < 0.2 ? ['d0'] : []), ...(object && method ? ['o0.m'] : [])]
  /** Code that reads a plain array compiles only when it writes no array: mostly none. */
  scope.pure = plain && r() < 0.8
  scope.writes = r() < 0.3 ? ['p1'] : []
  scope.hot = r() < 0.3
  // a call of String keeps the function in the interpreter at each call: only its loops compile
  let body = scope.hot && r() < 0.25 ? '    String(p0);\n' : ''
  for (let n = 0, locals = 1 + Math.floor(r() * 3); n < locals; n++) {
    body += `    let v${n} = ${expr(2)};\n`
    scope.reads.push(`v${n}`)
    scope.writes.push(`v${n}`)
  }
  if (r() < 0.25) {
    // a local that holds undefined until a write: a number or undefined, which its tests read
    body += '    let m0;\n'
    scope.reads.push('(m0 ?? c0)', '(m0 === undefined ? 0.5 : m0)', '(m0 == null ? c1 : m0)')
    scope.maybe = true
  }
  if (r() < 0.4) body += `    let b0 = ${cond(1)};\n`
  if (body.includes('let b0')) scope.bools.push('b0')
  if (r() < 0.3) {
    // closures that the function makes and calls, which read and write its variables
    body += `    const k0 = (u) => ${expr(2)} + u;\n`
    if (scope.writes.length && r() < 0.6) body += `    const k1 = (u) => { ${pick(scope.writes)} ${pick(ASSIGN)} u; return ${expr(1)}; };\n`
    if (scope.bools.length && r() < 0.5) body += `    const k2 = (u) => { if (${cond(1)}) ${pick(scope.bools)} = ${pick(['true', 'false'])}; return u; };\n`
    scope.calls.push('k0', ...['k1', 'k2'].filter((k) => body.includes(`const ${k}`)))
  }
  if (object) {
    scope.writes.push('o0.x', 'o0.y', 'o0.p.q')
    scope.bools.push('o0.f')
  }
  if (writesCaptured) {
    scope.writes.push('c0', 'c1')
    scope.bools.push('cb')
  }
  body += block(3, '    ', 2 + Math.floor(r() * 4))
  const roll = r()
  const end = roll < 0.1 ? '' : `    return ${roll < 0.17 ? cond(2) : roll < 0.6 ? pick(scope.writes) : expr(3)};\n`
  const params = (withDefault ? `p0, p1, p2, a, d = ${constant(CONSTANTS)}` : 'p0, p1, p2, a') + (fnArg ? ', g' : '')
  source += `  function f${k}(${params}) {\n${body}${end}  }\n`
  source += `  const a = new ${kind}(8);\n  for (let n = 0; n < 8; n++) a[n] = 3 - n * 1.25;\n`

  /** The arguments of each call: the first two compile the function, the others reach its guards and edges. */
  const first = [constant(SMALL), constant(SMALL), constant(SMALL)]
  for (let n = 0; n < 6; n++) {
    const args = n < 2 ? first : [constant(CONSTANTS), constant(SMALL), constant(CONSTANTS)]
    if (boolArg) args[2] = n < 2 ? 'true' : r() < 0.85 ? pick(['true', 'false']) : constant(SMALL)
    let array = 'a'
    if (n >= 2 && r() < 0.1) args[Math.floor(r() * 3)] = pick(['"7"', 'undefined', 'true', 'null'])
    if (n >= 2 && r() < 0.08) array = pick(['new Float32Array(8)', 'new Float64Array(3)', '[1, 2]'])
    let extra = ''
    if (withDefault && (fnArg || (n >= 2 && r() < 0.4))) extra = `, ${r() < 0.3 ? 'undefined' : constant(CONSTANTS)}`
    if (fnArg) extra += `, ${n < 2 ? 'sq' : pick(['sq', 'sq', 'shift', 'd0', '7'])}`
    source += `  call("${k} ${n}", () => f${k}(${args.join(', ')}, ${array}${extra}), a, t0, ${object ? 'o0' : 'null'}, () => show(c0) + " " + show(c1) + " " + cb);\n`
    if (object && n >= 2 && r() < 0.25) {
      // a frozen object throws on the next change: the change, not the case, fails
      source += `  try { ${pick([`o0 = ${literal()}`, 'o0.extra = 1', 'o0.x = "s"', 'o0.f = 1', 'Object.freeze(o0)',
        'Object.defineProperty(o0, "y", { get() { return 3 }, configurable: true })', 'o0.p = { q: 1, r: 2 }'])} } catch {}\n`
    }
    if (n >= 2 && r() < 0.3) source += `  c0 = ${r() < 0.1 ? '"s"' : constant(CONSTANTS)};\n`
    if (n >= 2 && r() < 0.05) source += '  cb = 1;\n'
    if (strings && n >= 2 && r() < 0.5) source += `  cs = ${pick(['"xyz"', '"abc"', '["ab", "c"].join("")', '""', '"€"', '"a".repeat(600) + "b".repeat(600)', '7'])};\n`
    if (n >= 2 && r() < 0.05) source += `  t0 = new ${pick(ARRAYS)}(${pick(['8', '2'])});\n`
    if (nested && n >= 2 && r() < 0.15) source += `  pq[1] = ${pick([`new ${pick(ARRAYS)}(8)`, '[1, 2]', '7', 'new Float64Array(2)'])};\n`
    if (nested && n >= 2 && r() < 0.15) source += `  ps[1] = ${pick(['"h€"', '7', '""', '"zzz"'])};\n`
    if (object && method && n >= 2 && r() < 0.15) source += '  try { o0.m = (v) => v - 1 } catch {}\n'
    if (records && n >= 2 && r() < 0.3) {
      source += `  ${pick(['pr[1].v = "s"', 'pr[0].w = 1', 'delete pr[2].u', 'pr[2] = 7', 'pr[1] = { v: 1, u: 2 }',
        `pr.push(${record()})`, 'pr.length = 5', `pr[0] = ${record()}`])};\n`
    }
  }
  return `${source}}\n// end ${k}\n`
}

/**
 * The functions that every program starts with: they print the bits of each value. A NaN prints as NaN: the spec leaves
 * its bits to the implementation, and with two NaN operands x86 gives the one that the register order picks.
 */
const PRELUDE = `const bits = new Float64Array(1);
const words = new Uint32Array(bits.buffer);
function show(v) {
  if (typeof v !== "number") return typeof v + ":" + String(v);
  if (v !== v) return "NaN";
  bits[0] = v;
  return words[1].toString(16) + "." + words[0].toString(16);
}
function dump(a) {
  let s = "";
  for (let n = 0; n < a.length; n++) s += show(a[n]) + ",";
  return s;
}
function fields(o) {
  let s = "";
  for (const k of Object.keys(o)) {
    const v = o[k];
    s += k + "=" + (typeof v === "number" ? show(v) : ArrayBuffer.isView(v) ? dump(v) : v && typeof v === "object" ? "{" + fields(v) + "}" : String(v)) + ";";
  }
  return s;
}
function call(id, run, a, t0, o0, captured) {
  try {
    const r = run();
    console.log(id, show(r), dump(a), dump(t0), o0 ? fields(o0) : "", captured());
  } catch (e) {
    console.log(id, "E", e.name, o0 ? fields(o0) : "", captured());
  }
}
`

/**
 * A program of count cases from seed.
 * @param {number} seed
 * @param {number} count
 * @returns {string}
 */
function generate(seed, count) {
  const r = random(seed)
  let program = `// kvik jit fuzz, seed ${seed}\n${PRELUDE}`
  for (let k = 0; k < count; k++) program += generateCase(k, r)
  return program
}

/**
 * Run file with kvik and the JIT on or off.
 * @param {string} kvik
 * @param {string} file
 * @param {boolean} jit
 * @returns {{ status: number | null, signal: string | null, stdout: string, stderr: string }}
 */
function execute(kvik, file, jit) {
  const env = { ...process.env, KVIK_JIT_MIN_OPS: '0', KVIK_JIT_LOG: '1' }
  const args = jit ? [file] : ['--jitless', file]
  // A JIT bug can loop forever: a run that takes a minute fails, killed by SIGTERM.
  return spawnSync(kvik, args, { env, encoding: 'utf8', maxBuffer: 1 << 28, timeout: 60000 })
}

/**
 * Generate rounds programs, from seed on, and compare their outputs with the JIT on and off.
 * @param {number} seed
 * @param {number} rounds
 * @param {number} count
 */
function run(seed, rounds, count) {
  const kvik = process.env.KVIK ?? process.execPath
  const folder = path.join('target', 'jit-fuzz')
  fs.mkdirSync(folder, { recursive: true })
  let compiled = 0
  let functions = 0

  for (let round = 0; round < rounds; round++) {
    const current = (seed + round) >>> 0
    const program = generate(current, count)
    const file = path.join(folder, `seed-${current}.mjs`)
    fs.writeFileSync(file, program)
    const on = execute(kvik, file, true)
    const off = execute(kvik, file, false)
    if (on.status !== 0 || off.status !== 0) {
      console.error(`seed ${current}: kvik failed, on ${on.status ?? on.signal}, off ${off.status ?? off.signal}`)
      console.error(on.stderr.split('\n').filter((line) => !line.startsWith('kvik jit:')).join('\n'))
      process.exit(1)
    }

    const names = new Set(on.stderr.match(/kvik jit: compiled f\d+ /g))
    compiled += names.size
    functions += count

    const left = on.stdout.split('\n')
    const right = off.stdout.split('\n')
    const line = left.findIndex((text, n) => text !== right[n])
    if (line >= 0 || left.length !== right.length) {
      const at = line >= 0 ? line : Math.min(left.length, right.length)
      const k = Number((right[at] ?? left[at]).split(' ')[0])
      const start = program.indexOf(`// case ${k}\n`)
      const end = program.indexOf(`// end ${k}\n`)
      const reproducer = path.join(folder, `case-${current}-${k}.mjs`)
      fs.writeFileSync(reproducer, PRELUDE + program.slice(start, end))
      console.error(`seed ${current}, case ${k}: the JIT differs from the interpreter`)
      console.error(`  on:  ${left[at]}\n  off: ${right[at]}`)
      console.error(`  reproducer: ${reproducer}`)
      process.exit(1)
    }
    fs.unlinkSync(file)
  }

  console.log(`${rounds} rounds from seed ${seed}: ${compiled} of ${functions} functions compiled, all equal`)
  if (compiled < functions * 0.7) {
    console.error('fewer than 70% of the functions compiled: the fuzzer no longer reaches the JIT')
    process.exit(1)
  }
}

const mode = process.argv[2]
if (mode === 'generate') {
  process.stdout.write(generate(Number(process.argv[3]), Number(process.argv[4])))
} else if (mode === 'run') {
  const seed = process.argv[3] === 'random' ? Math.floor(Math.random() * 2 ** 32) : Number(process.argv[3])
  run(seed, Number(process.argv[4] ?? 10), Number(process.argv[5] ?? 200))
} else {
  console.error('usage: fuzz.mjs generate <seed> <count> | run <seed|random> <rounds> <count>')
  process.exit(2)
}
