"""Tiny tokenizer-based bracket checker for .slint / .rs files (strings, comments, char literals aware)."""
import os, sys
def check(path, rust):
    s = open(path, encoding='utf8').read()
    stack, i, n, line = [], 0, len(s), 1
    pairs = {')': '(', ']': '[', '}': '{'}
    while i < n:
        c = s[i]
        if c == '\n': line += 1
        if s.startswith('//', i):
            while i < n and s[i] != '\n': i += 1
            continue
        if s.startswith('/*', i):
            j = s.find('*/', i + 2); j = n if j < 0 else j + 2
            line += s.count('\n', i, j); i = j; continue
        if c == '"':
            i += 1
            while i < n and s[i] != '"':
                if s[i] == '\\': i += 1
                if i < n and s[i] == '\n': line += 1
                i += 1
            i += 1; continue
        if rust and c == "'":
            # char literal ('x', '\n', '{') vs lifetime ('a)
            if i + 2 < n and s[i + 1] == '\\':
                j = s.find("'", i + 3); i = (j if j > 0 else i) + 1; continue
            if i + 2 < n and s[i + 2] == "'":
                i += 3; continue
        if c in '([{': stack.append((c, line))
        elif c in ')]}':
            if not stack or stack[-1][0] != pairs[c]:
                return f'line {line}: unexpected {c!r} (open: {stack[-1] if stack else None})'
            stack.pop()
        i += 1
    return None if not stack else f'unclosed {stack[-1]}'
bad = 0
for d, ext, rust in (('ui', '.slint', False), ('src', '.rs', True)):
    for f in sorted(os.listdir(d)):
        if f.endswith(ext):
            r = check(f'{d}/{f}', rust)
            print(('OK    ' if r is None else 'ERROR ') + f'{d}/{f}', r or '')
            bad += r is not None
sys.exit(1 if bad else 0)
