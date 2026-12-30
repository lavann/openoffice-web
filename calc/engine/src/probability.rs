//! Common probability integrals used by Calc's distributions and significance
//! tests. Evaluate complementary tails directly to avoid subtracting near 1.
use crate::value::err::{ILLEGAL_ARGUMENT, NO_CONVERGENCE};

pub fn log_gamma(mut z:f64)->f64 {
    let mut adjust=0.0;
    while z<12.0 { adjust-=z.ln(); z+=1.0; }
    let t=1.0/(z*z);
    let correction=(1.0/12.0+t*(-1.0/360.0+t*(1.0/1260.0+t*(-1.0/1680.0+
        t*(1.0/1188.0-t*691.0/360360.0)))))/z;
    (z-0.5)*z.ln()-z+0.5*std::f64::consts::TAU.ln()+correction+adjust
}

pub fn gamma(x:f64)->Result<f64,u16> {
    if x>0.0 {return Ok(log_gamma(x).exp());}
    if x.fract()==0.0 {return Err(ILLEGAL_ARGUMENT);}
    let pi=std::f64::consts::PI;
    Ok(pi/((pi*x).sin()*log_gamma(1.0-x).exp()))
}

fn nonzero(x:f64)->f64 {if x.abs()<1e-290 {1e-290_f64.copysign(x)}else{x}}

pub fn gamma_tails(shape:f64,x:f64)->Result<(f64,f64),u16> {
    if x<0.0 || shape<=0.0 {return Err(ILLEGAL_ARGUMENT);}
    if x==0.0 {return Ok((0.0,1.0));}
    if x==f64::INFINITY {return Ok((1.0,0.0));}
    let scale=(shape*x.ln()-x-log_gamma(shape)).exp();
    if x<shape+1.0 {
        let mut term=1.0/shape;
        let mut sum=term;
        for i in 1..=8192 {
            term*=x/(shape+i as f64);
            sum+=term;
            if term<=sum*2e-15 {
                let p=(sum*scale).clamp(0.0,1.0);
                return Ok((p,1.0-p));
            }
        }
    } else {
        let mut b=x+1.0-shape;
        let mut c=1e290;
        let mut d=1.0/nonzero(b);
        let mut result=d;
        for i in 1..=4096 {
            let k=i as f64;
            let a=k*(shape-k);
            b+=2.0;
            c=nonzero(b+a/c);
            d=1.0/nonzero(b+a*d);
            let step=c*d;
            result*=step;
            if (step-1.0).abs()<2e-15 {
                let q=(result*scale).clamp(0.0,1.0);
                return Ok((1.0-q,q));
            }
        }
    }
    Err(NO_CONVERGENCE)
}

pub fn log_beta(a:f64,b:f64)->f64 {log_gamma(a)+log_gamma(b)-log_gamma(a+b)}

pub fn beta(x:f64,a:f64,b:f64)->Result<f64,u16>{
    if a<=0.0 || b<=0.0 {return Err(ILLEGAL_ARGUMENT);}
    if x<=0.0 {return Ok(0.0);}
    if x>=1.0 {return Ok(1.0);}
    let reverse=x>(a+1.0)/(a+b+2.0);
    let (x,a,b)=if reverse {(1.0-x,b,a)} else {(x,a,b)};
    let scale=(a*x.ln()+b*(-x).ln_1p()-log_beta(a,b)).exp()/a;
    let mut c=1.0;
    let mut d=1.0/nonzero(1.0-(a+b)*x/(a+1.0));
    let mut result=d;
    for i in 1..=1024 {
        let m=i as f64;
        let t=a+2.0*m;
        let mut step=0.0;
        for term in [m*(b-m)*x/((t-1.0)*t),-(a+m)*(a+b+m)*x/(t*(t+1.0))] {
            c=nonzero(1.0+term/c);
            d=1.0/nonzero(1.0+term*d);
            step=d*c;
            result*=step;
        }
        if (step-1.0).abs()<2e-15 {
            let p=(result*scale).clamp(0.0,1.0);
            return Ok(if reverse {1.0-p}else{p});
        }
    }
    Err(NO_CONVERGENCE)
}

pub fn quantile(p:f64,decreasing:bool,mut high:f64,eval:impl Fn(f64)->Result<f64,u16>)->Result<f64,u16>{
    if !(0.0..=1.0).contains(&p){return Err(ILLEGAL_ARGUMENT);}
    if p==if decreasing {1.0}else{0.0} {return Ok(0.0);}
    if p==if decreasing {0.0}else{1.0} {return Err(ILLEGAL_ARGUMENT);}
    let too_low=|v:f64| if decreasing {v>p} else {v<p};
    let mut low=0.0;
    while too_low(eval(high)?) {
        low=high;
        high*=2.0;
        if high>1e100 {return Err(NO_CONVERGENCE);}
    }
    for _ in 0..160 {
        let mid=(high+low)*0.5;
        if mid==high || mid==low {break;}
        if too_low(eval(mid)?) {low=mid;}else{high=mid;}
    }
    Ok(high)
}

pub fn f_tail(x:f64,a:f64,b:f64)->Result<f64,u16> {
    if x<0.0 || a<1.0 || b<1.0 {return Err(ILLEGAL_ARGUMENT);}
    beta(b/(b+a*x), b/2.0,a/2.0)
}

pub fn t_tail(x:f64,dof:f64)->Result<f64,u16> {
    if x<0.0 || dof<1.0 {return Err(ILLEGAL_ARGUMENT);}
    beta(dof/(dof+x*x),dof/2.0,0.5)
}

pub fn log_choose(n:f64,k:f64)->f64 {
    log_gamma(n+1.0)-log_gamma(k+1.0)-log_gamma(n-k+1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complement_and_inverse_stay_accurate(){
        assert!((gamma_tails(1.0,50.0).unwrap().1/(-50f64).exp()-1.0).abs()<1e-12);
        assert!((beta(0.2,2.0,3.0).unwrap()-0.1808).abs()<1e-13);
        assert!((gamma(-0.5).unwrap()+2.0*std::f64::consts::PI.sqrt()).abs()<1e-12);
        let t=quantile(0.05,true,1.0,|x|t_tail(x,10.0)).unwrap();
        assert!((t-2.228138851986275).abs()<1e-11);
    }
}