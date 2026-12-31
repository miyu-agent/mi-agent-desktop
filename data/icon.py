"""icon.py <miyu-silhouette-white.svg> <miyu-silhouette-black.svg>: puts the silhouette, unchanged, on its ground. Writes data/litemiyu-desktop.svg and data/icons/*.png; the light one goes to light.svg, for comparison. Small sizes have less room around."""
import re, subprocess, sys
import math

def squircle(a,b,R,sm=.45):
    E=min((1+sm)*R,(b-a)/2); p=math.log(2)/-math.log(1-.29289/(1+sm)); n=14; c=[]
    for i in range(n+1):
        t=i/n*math.pi/2; u=math.cos(t)**(2/p); v=math.sin(t)**(2/p); c.append((E-E*u,E-E*v))   # from the left edge to the top edge
    q=[(a+x,a+y) for x,y in c]+[(b-x,a+y) for x,y in c[::-1]]+[(b-x,b-y) for x,y in c]+[(a+x,b-y) for x,y in c[::-1]]
    return 'M'+'L'.join(f'{x:.2f} {y:.2f}' for x,y in q)+'z'
def make(out,src,top,low,edge,room,m=8,R=30):
    s=open(src).read()
    g=re.search(r'<g transform.*</g>',s,re.S).group(0)
    k=(128-2*m-2*room)/5225; at=m+room
    open(out,'w').write(f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">
  <defs><linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{low}"/></linearGradient></defs>
  <path d="{squircle(m,128-m,R)}" fill="url(#a)"/>
  <path d="{squircle(m+.5,127.5-m,R-.5)}" fill="none" stroke="{edge}"/>
  <g transform="translate({at} {at}) scale({k:.7f})">
{g}
  </g>
</svg>
''')

white, black = sys.argv[1:3]
make('data/litemiyu-desktop.svg', white, '#3f4b63', '#1f2634', '#ffffff22', 9)
make('/tmp/small.svg', white, '#3f4b63', '#1f2634', '#ffffff22', 4, 2)
make('light.svg', black, '#ffffff', '#e6ebf3', '#0000001f', 9)
for s in (16, 24, 32, 48):
    big = subprocess.run(['rsvg-convert', '-w', str(s * 8), '-h', str(s * 8), '/tmp/small.svg'], capture_output=True, check=True).stdout
    subprocess.run(['magick', '-', '-filter', 'Lanczos', '-resize', f'{s}x{s}', '-strip', f'data/icons/{s}.png'], input=big, check=True)
