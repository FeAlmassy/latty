# Gera o latty-acordando.svg: um latty chega e acorda o que dormia. Uso: python3 acordando.py saida.svg
import sys
B,L,S,E,T,V='#f2e3c9','#fff6e3','#cdb592','#9c8465','#1e1e2e','#a6e3a1'
def rs(l): return ''.join(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{c}"/>' for x,y,w,h,c in l)
pes_a=rs([(5,20,2,2,S),(13,20,2,2,S)]); pes_b=rs([(9,20,2,2,S),(17,20,2,2,S)])
corpo=rs([(2,10,2,2,S),(20,10,2,2,S),(4,3,16,12,B),(4,3,16,1,L),(4,14,16,1,S),(6,5,12,8,T),(7,15,10,1,E),
 (2,16,20,4,B),(2,16,20,1,L),(2,19,20,1,S),(4,17.5,1,1,'#f38ba8'),(5,17.5,1,1,'#fab387'),(6,17.5,1,1,'#f9e2af'),
 (7,17.5,1,1,V),(8,17.5,1,1,'#89b4fa'),(11,17.5,1,1,E),(13,17.5,1,1,E),(15,17.5,1,1,E),(17,17.5,3,1,E)])
olhos=rs([(8,6,2,3,V),(14,6,2,3,V)]); fechados=rs([(7,8,3,1,V),(14,8,3,1,V)])
sorriso=rs([(10,10,1,1,V),(11,11,2,1,V),(13,10,1,1,V)]); boca=rs([(11,11,2,1,V)]); susto=rs([(11,10,2,2,V)])
z=lambda s:rs([(0,0,4*s,s,'#cba6f7'),(2*s,s,s,s,'#cba6f7'),(s,2*s,s,s,'#cba6f7'),(0,3*s,4*s,s,'#cba6f7')])
def kf(n,prop,pts): return f'@keyframes {n}{{'+''.join(f'{p}%{{{prop(v)}}}' for p,v in pts)+'}'
x=lambda v:f'transform:translate({v[0]}px,{v[1]}px)'; o=lambda v:f'opacity:{v}'
def so(*faixas):  # aparece só nessas faixas, sem esmaecer
    p=[(0,0)]
    for a,b in faixas: p+=[(a,1),(b,0)] if a else [(0,1),(b,0)]
    d=dict(p); d.setdefault(100,1 if faixas[-1][1]>=100 else 0)
    if faixas[-1][1]>=100: d[100]=1
    return sorted(d.items())
css=''.join([
 # quem chega: anda, cutuca três vezes, comemora e vai embora
 kf('anda',x,[(0,(-26,0)),(6,(-26,0)),(24,(17,0)),(30,(17,0)),(31.5,(21,0)),(33,(17,0)),(36,(17,0)),(37.5,(21,0)),(39,(17,0)),(42,(17,0)),(43.5,(22,0)),(45,(17,0)),(68,(17,0)),(84,(-26,0)),(100,(-26,0))]),
 kf('festa',x,[(0,(0,0)),(53,(0,0)),(55,(0,-3)),(57,(0,0)),(59,(0,-3)),(61,(0,0)),(100,(0,0))]),
 # quem dorme: balança a cada cutucada, e pula de susto
 kf('treme',x,[(0,(42,0)),(31,(42,0)),(32,(43,0)),(33,(42,0)),(37,(42,0)),(38,(43,0)),(39,(42,0)),(43,(42,0)),(44.5,(43.5,0)),(45.5,(43,-5)),(47.5,(43,0)),(53,(42,0)),(56,(42,0)),(58,(42,-3)),(60,(42,0)),(62,(42,-3)),(64,(42,0)),(100,(42,0))]),
 kf('dorme',o,so((0,44.5),(78,79),(83,84.5),(88,100))), kf('acordado',o,so((44.5,78),(79,83),(84.5,88))),
 kf('susto',o,so((44.5,52))), kf('feliz',o,so((52,86))), kf('quieto',o,so((0,44.5),(86,100))),
 kf('sono',o,so((0,44),(91,100))),
 kf('sobe',lambda v:f'transform:translate({v[0]}px,{v[1]}px);opacity:{v[2]}',[(0,(0,3,0)),(20,(.5,2,1)),(70,(2,-1,1)),(100,(3,-3,0))]),
 kf('passo',o,[(0,1),(50,0),(100,0)]), kf('passo2',o,[(0,0),(50,1),(100,1)]),
 kf('andando',o,so((6,24),(68,84))), kf('parado',o,so((0,6),(24,68),(84,100))),
 kf('pisca',o,so((0,27),(28,65),(66,100))), kf('pisca2',o,so((27,28),(65,66))),
])
cena='animation-duration:12s;animation-iteration-count:infinite;'
g=lambda n,c,t='step-end':f'<g style="animation-name:{n};animation-timing-function:{t}" class="c">{c}</g>'
pes=g('parado',pes_a+pes_b)+g('andando',f'<g class="p">{pes_a}</g><g class="q">{pes_b}</g>')
svg=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -7 72 31" width="720" height="310" shape-rendering="crispEdges" role="img" aria-label="Um latty chega e acorda o outro, que dormia"><style>{css}.c{{{cena}}}.p{{animation:passo .4s step-end infinite}}.q{{animation:passo2 .4s step-end infinite}}.z{{animation:sobe 3s linear infinite;opacity:0}}@media(prefers-reduced-motion:reduce){{*{{animation-play-state:paused!important}}}}</style>'''
svg+=g('treme',pes_a+pes_b+corpo+g('dorme',fechados)+g('acordado',olhos)+g('susto',susto)+g('feliz',sorriso)+g('quieto',boca)
 +g('susto',rs([(11,-5,2,4,'#fab387'),(11,0,2,2,'#fab387')]))
 +g('sono',f'<g transform="translate(20,0)"><g class="z">{z(1)}</g></g><g transform="translate(23,-3)"><g class="z" style="animation-delay:-1.5s">{z(.75)}</g></g>'),'ease-out')
svg+=g('anda',g('festa',pes+corpo+g('pisca',olhos)+g('pisca2',fechados)+sorriso,'ease-out'),'linear')+'</svg>\n'
open(sys.argv[1],'w').write(svg)
