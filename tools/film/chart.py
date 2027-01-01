"""The chart about the error of the camera, from the raw results in docs/. python tools/film/chart.py"""
import json, matplotlib; matplotlib.use('Agg')
import matplotlib.pyplot as plt, matplotlib.font_manager as fm
R,S=[fm.FontProperties(fname=f'crates/app/assets/figtree-{n}.ttf') for n in ('regular','semibold')]
NAME={'CupOnPlate':'Cup on plate','CanInBin':'Can into bin','Tower':'Cube on cube','AroundShaker':'Cup over the shaker','ClearDesk':'Clear the desk'}
fig=plt.figure(figsize=(12.8,16),dpi=125,facecolor='#101110')
def text(x,y,t,size,color="#a9a79f",font=R,**k): fig.text(x,y,t,color=color,font=font,size=size,**k)
text(.07,.925,'How wrong can the camera be?',46,'#f1efe8',S)
text(.07,.888,'Tasks the simulated arm finished, by error of the camera about where things stand',20)
for i,mm in enumerate((4,8,12)):
    a=json.load(open(f'docs/place-{mm}.json')); y=.625-.265*i
    text(.07,y+.178,f'{mm} mm off',30,'#f1efe8',S)
    text(.07,y+.062,str(sum(x['good'] for x in a)),70,'#7fe3cb',S); text(.07,y+.035,f'of {len(a)}',20)
    ax=fig.add_axes([.27,y,.66,.21],facecolor='#101110')
    for r,(t,n) in enumerate(NAME.items()):
        xs=sorted((x for x in a if x['task']==t),key=lambda x:not x['good'])
        for c,x in enumerate(xs): ax.add_patch(plt.Rectangle((c+13,-r),.8,.76,color='#5fd0b5' if x['good'] else '#ff7a4d'))
        ax.text(12.2,-r+.38,n,color='#d8d6cd',font=R,size=17,ha='right',va='center')
        ax.text(53.6,-r+.38,str(sum(x['good'] for x in xs)),color='#d8d6cd',font=R,size=17,va='center')
    ax.set_xlim(0,56); ax.set_ylim(-4.1,1); ax.axis('off')
text(.07,.04,'Each square is one try on a bench the program had not seen, 40 per task. Mint: done. Coral: failed or refused.\nError is one sigma. Simulated with contact physics, no real arm.',16,linespacing=1.5)
fig.savefig('media/6-camera-error.png',facecolor=fig.get_facecolor())
