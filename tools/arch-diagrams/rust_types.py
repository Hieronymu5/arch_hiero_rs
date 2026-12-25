"""Indexes the workspace's structs and enums: their docs, fields, field types, and variants."""
import glob, json, os, re, sys

# The workspace's crates folder, two levels above this script.
ROOT = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), 'crates') + '/'


def strip_tests(text):
    i = text.find('#[cfg(test)]\nmod tests')
    return text if i < 0 else text[:i]


def block(text, start):
    """The text inside the braces opening at or after `start`, and where it ends."""
    i = text.index('{', start)
    depth = 0
    for j in range(i, len(text)):
        if text[j] == '{':
            depth += 1
        elif text[j] == '}':
            depth -= 1
            if depth == 0:
                return text[i + 1:j], j
    return text[i + 1:], len(text)


def docs_before(text, at):
    lines = text[:at].rstrip().split('\n')
    doc = []
    for line in reversed(lines):
        s = line.strip()
        if s.startswith('///'):
            doc.insert(0, s[3:].strip())
        elif s.startswith('#[') or s == '' and not doc:
            continue
        else:
            break
    return ' '.join(doc)


def items(body):
    """The items of a struct's or enum's body: each with its docs and its code, comments and
    attributes left out, split at top-level commas."""
    out, doc, code, depth, attr = [], [], '', 0, 0
    for raw in body.split('\n'):
        line = raw.strip()
        if attr or line.startswith('#['):
            attr += line.count('[') - line.count(']')
            continue
        if line.startswith('///'):
            doc.append(line[3:].strip())
            continue
        if line.startswith('//') or not line:
            continue
        line = re.sub(r'\s//.*$', '', line)
        for ch in line:
            if ch in '<([{':
                depth += 1
            elif ch in '>)]}':
                depth -= 1
            if ch == ',' and depth == 0:
                out.append((' '.join(doc), code.strip()))
                doc, code = [], ''
            else:
                code += ch
        code += ' '
    if code.strip():
        out.append((' '.join(doc), code.strip()))
    return out


def fields_of(body):
    out = []
    for doc, code in items(body):
        m = re.match(r'(?:pub(?:\([^)]*\))?\s+)?(\w+)\s*:\s*(.+)$', code)
        if m:
            out.append({'name': m.group(1), 'type': m.group(2).strip(), 'doc': doc})
    return out


def variants_of(body):
    out = []
    for doc, code in items(body):
        m = re.match(r'(\w+)\s*(.*)$', code)
        if m:
            out.append({'name': m.group(1), 'payload': m.group(2).strip(), 'doc': doc})
    return out


index = {}
for path in sorted(glob.glob(ROOT + '**/src/**/*.rs', recursive=True)):
    if os.path.basename(path) == 'tests.rs' or path.endswith('_tests.rs'):
        continue
    text = strip_tests(open(path).read())
    crate = path[len(ROOT):].split('/src/')[0].split('/')[-1]
    for m in re.finditer(r'^\s*pub(?:\([^)]*\))? (struct|enum) (\w+)(<[^{;(]*>)?\s*(\{|\(|;|where)', text, re.M):
        kind, name = m.group(1), m.group(2)
        entry = {'kind': kind, 'crate': crate, 'file': path[len(ROOT):],
                 'doc': docs_before(text, m.start()), 'generics': (m.group(3) or '')}
        if m.group(4) in ('{', 'where'):
            body, _ = block(text, m.start())
            if kind == 'struct':
                entry['fields'] = fields_of(body)
            else:
                entry['variants'] = variants_of(body)
        elif m.group(4) == '(':
            end = text.index(';', m.end())
            entry['tuple'] = text[m.end():end].rstrip(')').strip()
        index.setdefault(name, []).append(entry)
json.dump(index, open(sys.argv[1], 'w'), indent=1)
print(len(index), 'types')
