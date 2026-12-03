"""A small SNBT reader for command output (`/data get`), standard library only.

Numbers keep their value (the type suffix is dropped), typed arrays become lists, strings stay strings.
"""
import re

_NUMBER = re.compile(r'[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?[bBsSlLfFdD]?$')
_BARE = re.compile(r'[A-Za-z0-9_\-.+:]+')
_KEY = re.compile(r'[A-Za-z0-9_\-.+]+')


class SnbtError(ValueError):
    pass


def parse(text):
    p = _Parser(text)
    value = p.value()
    p.ws()
    return value


def find_all(text):
    """Every top-level `{...}` compound in `text`, parsed, in order (command output may hold several)."""
    out, i = [], 0
    while True:
        i = text.find('{', i)
        if i < 0:
            return out
        p = _Parser(text, i)
        try:
            out.append(p.value())
            i = p.i
        except SnbtError:
            i += 1


class _Parser:
    def __init__(self, text, i=0):
        self.s, self.i = text, i

    def ws(self):
        while self.i < len(self.s) and self.s[self.i] in ' \t\r\n':
            self.i += 1

    def peek(self):
        self.ws()
        return self.s[self.i] if self.i < len(self.s) else ''

    def expect(self, ch):
        if self.peek() != ch:
            raise SnbtError(f'expected {ch!r} at {self.i}: {self.s[self.i:self.i + 30]!r}')
        self.i += 1

    def value(self):
        ch = self.peek()
        if ch == '{':
            return self.compound()
        if ch == '[':
            return self.list()
        if ch in '"\'':
            return self.quoted()
        m = _BARE.match(self.s, self.i)
        if not m:
            raise SnbtError(f'unexpected {self.s[self.i:self.i + 30]!r}')
        self.i = m.end()
        word = m.group(0)
        if _NUMBER.match(word):
            core = word[:-1] if word[-1] in 'bBsSlLfFdD' else word
            try:
                return int(core)
            except ValueError:
                return float(core)
        if word == 'true':
            return 1
        if word == 'false':
            return 0
        return word

    def quoted(self):
        q = self.s[self.i]
        self.i += 1
        out = []
        while self.i < len(self.s):
            c = self.s[self.i]
            if c == '\\':
                out.append(self.s[self.i + 1])
                self.i += 2
                continue
            if c == q:
                self.i += 1
                return ''.join(out)
            out.append(c)
            self.i += 1
        raise SnbtError('unterminated string')

    def key(self):
        if self.peek() in '"\'':
            return self.quoted()
        m = _KEY.match(self.s, self.i)
        if not m:
            raise SnbtError(f'bad key at {self.i}')
        self.i = m.end()
        return m.group(0)

    def compound(self):
        self.expect('{')
        out = {}
        if self.peek() == '}':
            self.i += 1
            return out
        while True:
            k = self.key()
            self.expect(':')
            out[k] = self.value()
            if self.peek() == ',':
                self.i += 1
                continue
            self.expect('}')
            return out

    def list(self):
        self.expect('[')
        if self.s[self.i:self.i + 2] in ('B;', 'I;', 'L;'):
            self.i += 2
        out = []
        if self.peek() == ']':
            self.i += 1
            return out
        while True:
            out.append(self.value())
            if self.peek() == ',':
                self.i += 1
                continue
            self.expect(']')
            return out
