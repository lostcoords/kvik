// A function takes the name of the field or method that it is defined in: a shorthand method, a function and an arrow
// function in a field, a method of a class, a method whose name is not ASCII, and a method that a call inlines and
// refuses.
const shapes = {
  area(w, h) {
    let s = 0
    for (let i = 0; i < w; i++) s += h
    return s
  },
  scale: function (x) {
    return x * 2 + 1
  },
  shift: (x) => x - 1,
  label(x) {
    return `#${x}`.length
  },
  größe(x) {
    return x * 3
  },
}
class Grid {
  cells(n) {
    let s = 0
    for (let i = 0; i < n; i++) s += i
    return s
  }
}
function framed(o, x) {
  return o.label(x) + x
}
let total = 0
for (let i = 0; i < 5; i++) {
  total += shapes.area(i, 2) + shapes.scale(i) + shapes.shift(i) + new Grid().cells(i) + framed(shapes, i) + shapes.größe(i)
}
console.log(total)
