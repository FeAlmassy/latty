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
# bravo: sobrancelhas franzidas, olhos apertados e a boca virada para baixo
bravo=rs([(7,5,1,1,'#f38ba8'),(8,6,1,1,'#f38ba8'),(9,7,1,1,'#f38ba8'),(16,5,1,1,'#f38ba8'),(15,6,1,1,'#f38ba8'),(14,7,1,1,'#f38ba8'),
 (8,7,1,2,V),(9,8,1,1,V),(15,7,1,2,V),(14,8,1,1,V),(11,10,2,1,V),(10,11,1,1,V),(13,11,1,1,V)])
z=lambda s:rs([(0,0,4*s,s,'#cba6f7'),(2*s,s,s,s,'#cba6f7'),(s,2*s,s,s,'#cba6f7'),(0,3*s,4*s,s,'#cba6f7')])
def kf(n,prop,pts): return f'@keyframes {n}{{'+''.join(f'{p}%{{{prop(v)}}}' for p,v in pts)+'}'
x=lambda v:f'transform:translate({v[0]}px,{v[1]}px)'; o=lambda v:f'opacity:{v}'
def so(*faixas):  # aparece só nessas faixas, sem esmaecer
    p=[(0,0)]
    for a,b in faixas: p+=[(a,1),(b,0)] if a else [(0,1),(b,0)]
    d=dict(p); d.setdefault(100,1 if faixas[-1][1]>=100 else 0)
    if faixas[-1][1]>=100: d[100]=1
    return sorted(d.items())
F={'y':['   ','# #','# #','###','  #','## '],'o':['   ','###','# #','# #','###'],'g':['   ','###','# #','###','  #','## '],'c':['   ','###','#  ','#  ','###'],
 'd':['  #','###','# #','# #','###'],'e':['   ','###','# #','## ','###'],'5':['###','#  ','###','  #','## '],'m':['     ','#####','# # #','# # #','# # #'],
 'r':['   ','###','#  ','#  ','#  '],'i':['#',' ','#','#','#'],'n':['   ','###','# #','# #','# #'],'!':['#','#','#',' ','#'],'.':[' ',' ',' ',' ','#'],' ':['  ']*5}
D=.7  # lado do quadradinho das letras
def balao(texto,cx):
    """Um balão com a ponta para baixo, no meio de `cx`."""
    w=sum(len(F[c][0])+1 for c in texto)-1; W=(w+4)*D; x0=min(max(cx-W/2,.7),72-.7-W); y0=-9.7; r=[]; H=10*D
    borda,papel='#45475a','#ffffff'
    for m,cor in ((0,borda),(D,papel)):
        r+=[(x0+D,y0+m,W-2*D,H-2*m,cor),(x0+m,y0+D,W-2*m,H-2*D,cor)]
    r+=[(cx-1.5*D,y0+H-D,3*D,D,papel),(cx-1.5*D-D,y0+H-D,D,D,borda),(cx+1.5*D,y0+H-D,D,D,borda),(cx-1.5*D,y0+H,D,D,borda),(cx-.5*D,y0+H,D,D,papel),(cx+.5*D,y0+H,D,D,borda),(cx-.5*D,y0+H+D,D,D,borda)]
    x=x0+2*D
    for c in texto:
        for l,fila in enumerate(F[c]): r+=[(x+k*D,y0+(2+l)*D,D,D,'#1e1e2e') for k,b in enumerate(fila) if b=='#']
        x+=(len(F[c][0])+1)*D
    return rs([tuple(round(v,2) if not isinstance(v,str) else v for v in q) for q in r])
css=''.join([
 # quem chega: anda, chama, cutuca três vezes, manda trabalhar, desiste e vai embora bravo
 kf('anda',x,[(0,(-26,0)),(4,(-26,0)),(19,(17,0)),(33,(17,0)),(34,(21,0)),(35,(17,0)),(36,(17,0)),(37,(21,0)),(38,(17,0)),(39.5,(17,0)),(40.5,(22,0)),(41.5,(17,0)),(84,(17,0)),(97,(-26,0)),(100,(-26,0))]),
 # quem dorme: balança a cada cutucada, e pula de susto
 kf('treme',x,[(0,(42,0)),(33.5,(42,0)),(34.3,(43,0)),(35,(42,0)),(36.5,(42,0)),(37.3,(43,0)),(38,(42,0)),(40,(42,0)),(41,(43.5,0)),(42,(43,-5)),(43.5,(43,0)),(48,(42,0)),(100,(42,0))]),
 kf('dorme',o,so((0,41),(68,69),(71,100))), kf('acordado',o,so((41,68),(69,71))),
 kf('susto',o,so((41,48))), kf('quieto',o,so((0,41),(48,100))),
 kf('sono',o,so((0,31),(74,100))),
 kf('yo',o,so((21,30))), kf('yoyo',o,so((32,41))), kf('code',o,so((48,58))), kf('cinco',o,so((59.5,71))), kf('nada',o,so((75,83))),
 kf('sobe',lambda v:f'transform:translate({v[0]}px,{v[1]}px);opacity:{v[2]}',[(0,(0,3,0)),(20,(.5,2,1)),(70,(2,-1,1)),(100,(3,-3,0))]),
 kf('passo',o,[(0,1),(50,0),(100,0)]), kf('passo2',o,[(0,0),(50,1),(100,1)]),
 kf('andando',o,so((4,19),(84,97))), kf('parado',o,so((0,4),(19,84),(97,100))),
 kf('pisca',o,so((0,27),(27.8,62),(62.8,75))), kf('pisca2',o,so((27,27.8),(62,62.8))),
 kf('sorri',o,so((0,71))), kf('serio',o,so((71,75))), kf('bravo',o,so((75,100))),
])
cena='animation-duration:15s;animation-iteration-count:infinite;'
g=lambda n,c,t='step-end':f'<g style="animation-name:{n};animation-timing-function:{t}" class="c">{c}</g>'
pes=g('parado',pes_a+pes_b)+g('andando',f'<g class="p">{pes_a}</g><g class="q">{pes_b}</g>')
svg=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -10 72 34" width="720" height="340" shape-rendering="crispEdges" role="img" aria-label="Um latty acorda o outro: yo, go code. O outro responde: 5 more min, e dorme de novo"><style>{css}.c{{{cena}}}.p{{animation:passo .4s step-end infinite}}.q{{animation:passo2 .4s step-end infinite}}.z{{animation:sobe 3s linear infinite;opacity:0}}@media(prefers-reduced-motion:reduce){{*{{animation-play-state:paused!important}}}}</style>'''
svg+=g('treme',pes_a+pes_b+corpo+g('dorme',fechados)+g('acordado',olhos)+g('susto',susto)+g('quieto',boca)
 +g('susto',rs([(11,-4,2,3.5,'#fab387'),(11,.5,2,1.7,'#fab387')]))
 +g('sono',f'<g transform="translate(20,0)"><g class="z">{z(1)}</g></g><g transform="translate(23,-3)"><g class="z" style="animation-delay:-1.5s">{z(.75)}</g></g>'),'ease-out')
svg+=g('anda',pes+corpo+g('pisca',olhos)+g('pisca2',fechados)+g('sorri',sorriso)+g('serio',boca)+g('bravo',bravo),'linear')
svg+=g('yo',balao('yo',29))+g('yoyo',balao('yo!!',29))+g('code',balao('go code',29))+g('cinco',balao('5 more min',54))+g('nada',balao('...',29))+'</svg>\n'
open(sys.argv[1],'w').write(svg)
