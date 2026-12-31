/**
 * Runs before the first paint: marks JavaScript, applies the motion choice and,
 * on a first visit to the home page, holds the hero briefly for the intro.
 */
export const INIT_SCRIPT = `(()=>{var r=document.documentElement;r.classList.add("js");var m,s;try{m=localStorage.getItem("yimall-motion");s=localStorage.getItem("yimall-intro")}catch(e){}var still=m?m==="off":matchMedia("(prefers-reduced-motion: reduce)").matches;if(still)r.classList.add("still");var c=navigator.connection;if(!still&&!s&&!location.hash&&/^\\/(en)?$/.test(location.pathname)&&!(c&&c.saveData))r.classList.add("intro-wait")})()`;
