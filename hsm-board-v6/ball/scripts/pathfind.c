/* Two-layer grid router with negotiated congestion. gcc -O2 -static -o pathfind pathfind.c -lm
   in: nx ny n g viacost; per link: net start, then blockF blockB blockV goalF goalB (nx*ny bytes each); then costF costB
   out: per link the list of cell,layer from start to goal */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <float.h>
#include <time.h>
static int nx,ny,n,N; static double g; static float vc;
typedef struct{int net,start;unsigned char*b[3],*go[2];int*path,len,hot,goal;}L;
static L*k; static float*K[2],*hist[3],*dist; static int*prev; 
static float*hd;static int*hv,hn,cap;
static void push(float d,int v){if(hn+1>=cap){cap*=2;hd=realloc(hd,cap*4);hv=realloc(hv,cap*4);}int i=++hn;while(i>1&&hd[i/2]>d){hd[i]=hd[i/2];hv[i]=hv[i/2];i/=2;}hd[i]=d;hv[i]=v;}
static int pop(float*d){int r=hv[1];*d=hd[1];float x=hd[hn];int v=hv[hn--];int i=1;while(2*i<=hn){int c=2*i;if(c<hn&&hd[c+1]<hd[c])c++;if(hd[c]>=x)break;hd[i]=hd[c];hv[i]=hv[c];i=c;}hd[i]=x;hv[i]=v;return r;}
static unsigned short *tot[3],*own[3]; /* how many tracks and vias block each cell: all nets, and this link's own net */
typedef struct{int n,*x,*y;}D_; static D_ dT,dV,dW;
static D_ mk(double r){D_ d;int R=r/g+1;d.n=0;d.x=malloc((2*R+1)*(2*R+1)*4);d.y=malloc((2*R+1)*(2*R+1)*4);for(int j=-R;j<=R;j++)for(int i=-R;i<=R;i++)if((i*i+j*j)*g*g<r*r-1e-9){d.x[d.n]=i;d.y[d.n++]=j;}return d;}
static void put(unsigned short*a,int c,D_*d,int s){int x=c%nx,y=c/nx;for(int i=0;i<d->n;i++){int X=x+d->x[i],Y=y+d->y[i];if(X>=0&&Y>=0&&X<nx&&Y<ny)a[Y*nx+X]+=s;}}
static D_ dZ[64]; static int zx0,zy0,zx1=-1,zy1; /* an open area where wires keep further apart */
#define DT(c,i) ((c)%nx>=zx0&&(c)%nx<=zx1&&(c)/nx>=zy0&&(c)/nx<=zy1?&dZ[(i)&63]:&dT)
static void lay(unsigned short**a,L*o,int s){for(int m=0;m<o->len;m++){int u=o->path[m],C=u%N,l=u/N;put(a[l],C,DT(C,o->net),s);put(a[2],C,&dV,s);if(m&&o->path[m-1]/N!=l){put(a[0],C,&dV,s);put(a[1],C,&dV,s);put(a[2],C,&dW,s);}}}
static inline float oct(int dx,int dy){dx=abs(dx);dy=abs(dy);return dx>dy?dx+.414f*dy:dy+.414f*dx;}
#define HH(c) 1.3f*oct((c)%nx-GX,(c)/nx-GY)   /* straight-line distance still to go: aims the search at its goal */
#define OCC(l,c) (tot[l][c]>own[l][c])
static unsigned rs=1;static unsigned rnd(void){rs^=rs<<13;rs^=rs>>17;rs^=rs<<5;return rs>>3;}   /* fixed seed: the same run gives the same board */
int main(int c,char**v){double TW=atof(v[1]),CL=atof(v[2]),VD=atof(v[3]);int iters=atoi(v[4]);float PMAX=c>5?atof(v[5]):60;time_t T0=time(0);if(c>9)rs=1+atoi(v[9]);for(int i=0;i<9;i++)rnd();float H0=c>7?atof(v[7]):0;int FULL=c>6?atoi(v[6]):40;
 if(scanf("%d %d %d %lf %f",&nx,&ny,&n,&g,&vc)!=5)return 1;getchar();N=nx*ny;int*ord=malloc(n*4);for(int i=0;i<n;i++)ord[i]=i;k=calloc(n,sizeof(L));
 for(int i=0;i<n;i++){if(scanf("%d %d",&k[i].net,&k[i].start)!=2)return 1;getchar();for(int j=0;j<5;j++){unsigned char*p=malloc(N);if(fread(p,1,N,stdin)!=N)return 1;if(j<3)k[i].b[j]=p;else k[i].go[j-3]=p;}for(int z=0;z<N;z++)if(k[i].go[0][z])k[i].goal=z;}
 for(int l=0;l<2;l++){K[l]=malloc(N*4);hist[l]=calloc(N,4);unsigned char*p=malloc(N);if(fread(p,1,N,stdin)!=N)return 1;for(int i=0;i<N;i++)K[l][i]=p[i]/10.0f;}
 hist[2]=calloc(N,4);dist=malloc(2*N*4);prev=malloc(2*N*4);cap=1<<20;hd=malloc(cap*4);hv=malloc(cap*4);for(int j=0;j<3;j++){tot[j]=calloc(N,2);own[j]=calloc(N,2);}dT=mk(TW+CL);{double zr;char*e=getenv("ZRAD");if(getenv("ZONE")&&sscanf(getenv("ZONE"),"%d %d %d %d %lf",&zx0,&zy0,&zx1,&zy1,&zr)==5)for(int i=0;i<64;i++){double r=zr;if(e&&*e){r=strtod(e,&e);if(*e)e++;}dZ[i]=mk(r);}}dV=mk(VD/2+CL+TW/2);dW=mk(VD+CL);
 int D[8]={1,-1,nx,-nx,nx+1,nx-1,1-nx,-nx-1};float pres=.6;if(getenv("WARM")){FILE*w=fopen(getenv("WARM"),"r");for(int q=0;q<n;q++){int L;if(!w||fscanf(w,"%d",&L)!=1)return 2;k[q].len=L;k[q].path=malloc((L+1)*4);for(int m=0;m<L;m++)if(fscanf(w,"%d",k[q].path+m)!=1)return 2;lay(tot,&k[q],1);}fclose(w);pres=1;}   /* start from an earlier layout, so its order of wires is kept */
 int bad=0,bst=1<<30,**bp=calloc(n,sizeof(int*)),*bl=calloc(n,4);
 for(int it=0;it<iters;it++){bad=0;
  for(int i=n-1;i>0;i--){int j=it?rnd()%(i+1):i,t=ord[i];ord[i]=ord[j];ord[j]=t;}
  for(int qq=0;qq<n;qq++){int q=ord[qq]; if(it>=FULL&&!k[q].hot&&rnd()%12)continue; for(int o=0;o<n;o++)if(k[o].net==k[q].net)lay(own,&k[o],1);
   for(int i=0;i<2*N;i++)dist[i]=FLT_MAX;hn=0;dist[k[q].start]=0;prev[k[q].start]=-1;int GX=k[q].goal%nx,GY=k[q].goal/nx;push(HH(k[q].start%N),k[q].start);int e=-1;
   while(hn){float d;int u=pop(&d);int C=u%N,l=u/N;if(d>dist[u]+HH(C)+1e-3f*(1+d*.01f))continue;d=dist[u];if(k[q].go[l][C]){e=u;break;}
    for(int j=0;j<8;j++){int w=C+D[j];if(w<0||w>=N||k[q].b[l][w])continue;float o=OCC(l,w);float nd=d+(j<4?1:1.414f)*(K[l][w]+hist[l][w]*(H0+o)+pres*o*4);int z=w+l*N;if(nd<dist[z]){dist[z]=nd;prev[z]=u;push(nd+HH(w),z);}}
    if(!k[q].b[2][C]){int z=C+(1-l)*N;float o=OCC(2,C);float nd=d+vc+o*pres*20+hist[2][C]*20*(H0+o);if(nd<dist[z]){dist[z]=nd;prev[z]=u;push(nd+HH(C),z);}}}
   for(int o=0;o<n;o++)if(k[o].net==k[q].net)lay(own,&k[o],-1);lay(tot,&k[q],-1);
   if(e<0){fprintf(stderr,"no way for link %d\n",q);k[q].len=0;continue;}
   int m=0;for(int u=e;u>=0;u=prev[u])m++;k[q].path=realloc(k[q].path,m*4);k[q].len=m;for(int u=e;u>=0;u=prev[u])k[q].path[--m]=u;lay(tot,&k[q],1);
  }
  for(int q=0;q<n;q++){for(int o=0;o<n;o++)if(k[o].net==k[q].net)lay(own,&k[o],1);
   int b=0;if(getenv("SHOW"))for(int m=0;m<k[q].len;m++){int u=k[q].path[m],C=u%N,l=u/N,z=m&&k[q].path[m-1]/N!=l&&OCC(2,C);if(OCC(l,C)||z)fprintf(stderr,"@ %d %d %.1f %.1f %s\n",it,k[q].net,C%nx*g,C/nx*g,z?"via":l?"back":"front");}for(int m=0;m<k[q].len;m++){int u=k[q].path[m],C=u%N,l=u/N;if(OCC(l,C)){b++;for(int y=-2;y<=2;y++)for(int x=-2;x<=2;x++){int w=C+y*nx+x;if(w>=0&&w<N)hist[l][w]+=.12f;}}if(m&&k[q].path[m-1]/N!=l&&OCC(2,C)){b++;for(int y=-2;y<=2;y++)for(int x=-2;x<=2;x++){int w=C+y*nx+x;if(w>=0&&w<N)hist[2][w]+=.3f;}}}
   if(!k[q].len)b=1000;bad+=b;k[q].hot=b>0;for(int o=0;o<n;o++)if(k[o].net==k[q].net)lay(own,&k[o],-1);}
  if(it%20==0||!bad)fprintf(stderr,"iter %d conflicts %d\n",it,bad); if(bad<bst){bst=bad;fprintf(stderr,"best %d at %d\n",bad,it);for(int q=0;q<n;q++){bl[q]=k[q].len;bp[q]=realloc(bp[q],(k[q].len+1)*4);memcpy(bp[q],k[q].path,k[q].len*4);}} if(!bad||(c>8&&time(0)-T0>atoi(v[8])))break; pres*=1.25; if(pres>PMAX)pres=PMAX;}
 bad=bst;for(int q=0;q<n;q++){k[q].len=bl[q];k[q].path=bp[q];} fprintf(stderr,"END conflicts %d\n",bad);
 for(int q=0;q<n;q++){printf("%d",k[q].len);for(int m=0;m<k[q].len;m++)printf(" %d",k[q].path[m]);puts("");}
 return 0;}
