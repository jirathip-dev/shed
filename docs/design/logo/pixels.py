import sys
P = {'c': '#efe5cf', 'b': '#8a6542', 'k': '#2c2723', 'l': '#cfbd98', 'e': '#1b1512', 'r': '#b8c7d3',
     'w': '#8a6542', 'v': '#6a4630', 'd': '#4a3122', 's': '#6fb4e2', 'g': '#7fa16f', 't': '#6a4630'}
G16 = """
................
......bbb.......
...kkcecc.......
.....lcccbt.....
......cccbbt....
......rrrr......
.....rrwwrr.....
....rrwwwwrr....
...rrwwwwwwrr...
..rrvwwwwwwvrr..
....wwsddwww....
....wwwddwww....
....wwwddwww....
gggggggggggggggg
gggggggggggggggg
gggggggggggggggg
"""
BIRD = """
................................
................................
............bbbbb...............
...........bbbbbbb..............
...........cdeddcc..............
...kkkkkkkkccccccccc............
.....llllllcccccccccb...........
............cccccccbbt..........
............cccccccbsbt.........
.............ccccccbbbbt........
..............cccccbbb..t.......
...............kk...............
"""

def g32():
    g = [['.'] * 32 for _ in range(32)]
    for y in range(12, 22):
        ol, orr = 15 - (y - 12), 16 + (y - 12)
        for x in range(ol, orr + 1):
            g[y][x] = 'r' if x <= ol + 2 or x >= orr - 2 else 'w'
    for y in range(22, 28):
        for x in range(8, 24):
            g[y][x] = 'w'
    for y in range(15, 28):
        for x in (12, 19):
            if g[y][x] == 'w':
                g[y][x] = 'v'
    for y in range(21, 28):
        for x in range(14, 18):
            g[y][x] = 'd'
    g[24][16] = 'c'
    for y in range(22, 25):
        for x in range(9, 12):
            g[y][x] = 's'
    for y in range(28, 32):
        g[y] = ['g'] * 32
    for y, row in enumerate(BIRD.strip('\n').split('\n')):
        for x, ch in enumerate(row):
            if ch != '.':
                g[y][x] = ch
    return '\n'.join(''.join(r) for r in g)
def svg(grid, name):
    rows = [r for r in grid.strip('\n').split('\n')]
    n = len(rows)
    rad = {16: 3, 32: 7}[n]
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n} {n}" shape-rendering="crispEdges">',
           f'  <clipPath id="t"><rect width="{n}" height="{n}" rx="{rad}"/></clipPath>',
           f'  <g clip-path="url(#t)">', f'    <rect width="{n}" height="{n}" fill="#13263d"/>']
    for y, row in enumerate(rows):
        assert len(row) == n, (name, y, len(row))
        x = 0
        while x < n:
            ch = row[x]; e = x
            while e < n and row[e] == ch: e += 1
            if ch != '.':
                out.append(f'    <rect x="{x}" y="{y}" width="{e-x}" height="1" fill="{P[ch]}"/>')
            x = e
    out += ['  </g>', '</svg>', '']
    open(name, 'w').write('\n'.join(out))
svg(G16, 'shed-16.svg'); svg(g32(), 'shed-32.svg')
