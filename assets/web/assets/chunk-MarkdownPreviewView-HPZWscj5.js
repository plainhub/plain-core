import{nn as e,tl as t}from"./chunk-full-app-CPs61217.js";import{A as n,L as r,N as i,et as a,k as o,z as s}from"./chunk-framework-C3Q4n2MY.js";import{t as c}from"./chunk-markdown-renderer-BfdJs9xZ.js";import{t as l}from"./chunk-MarkdownContent-2Vrmbf_V.js";var u={class:`md-preview-page`},d={class:`md-preview-main`},f=`# Heading 1

## Heading 2

### Heading 3

#### Heading 4

This is a regular paragraph with some content. It demonstrates the unified markdown reading theme. The quick brown fox jumps over the lazy dog. Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.

---

## Text Formatting

You can use **bold text**, *italic text*, and ***both***. There's also ~~strikethrough~~ and \`inline code\` formatting. superscript: x^2^, subscript: H~2~O, ++inserted text++, and ==marked text==.

## Lists

### Unordered List
- First item
- Second item
  - Nested item
  - Another nested item
- Third item

### Ordered List
1. First step
2. Second step
3. Third step

### Task List
- [x] Completed task
- [x] Another completed task
- [ ] Pending task

## Code Blocks

\`\`\`kotlin
fun main() {
    val greeting = "Hello, Markdown!"
    println(greeting)
}
\`\`\`

\`\`\`javascript
function fibonacci(n) {
    if (n <= 1) return n;
    return fibonacci(n - 1) + fibonacci(n - 2);
}
\`\`\`

## Blockquotes

> "This is a blockquote. It's often used to highlight important information or quotes from other sources."
> - Source attribution

> Nested blockquote with multiple lines.
> Each line starts with a > character.

## Tables

| Feature | Description |
|---------|-------------|
| Headings | Clear hierarchy with proper spacing |
| Code | Dark background with monospace font |
| Quote | Muted text with left accent border |
| Table | Clean borders, comfortable rows with rounded corners |

## Links

[Visit PlainApp](https://plainapp.app) for more information.

## Images

![Placeholder Image](https://picsum.photos/600/300)

## Math

Inline math: $E = mc^2$

Block math:
$$
\\int_0^1 x^2 dx = \\frac{1}{3}
$$

## Definition List

Term 1
: Definition for term 1

Term 2
: Definition for term 2

## Footnotes

Here is a footnote reference[^1].

[^1]: This is the footnote content.
`,p=t(s({__name:`MarkdownPreviewView`,setup(t){let s=c(!1),p=o(()=>s.render(f));return(t,o)=>{let s=e;return a(),i(`div`,u,[o[0]||=n(`header`,{class:`md-preview-header`},[n(`h1`,null,`Markdown Preview`)],-1),n(`main`,d,[r(l,{html:p.value},null,8,[`html`])]),r(s)])}}}),[[`__scopeId`,`data-v-be1b3994`]]);export{p as default};