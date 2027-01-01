// The look of Echo's web player (site/player.js): one text for every page that has it. A clip's page carries it inside itself, so the
// player is right from the first moment; the front page fetches it as /player.css once somebody presses "Watch the trailer".
//   GET /player.css. Open to everybody, nothing is counted.

export const PLAYER_CSS = `.ep video{cursor:pointer}
.epui{position:absolute;inset:0;pointer-events:none}
.epbig{position:absolute;left:50%;top:50%;width:54px;height:54px;margin:-27px 0 0 -27px;border-radius:50%;background:#1a1a1f8c;backdrop-filter:blur(6px);-webkit-backdrop-filter:blur(6px);display:grid;place-items:center;pointer-events:auto;cursor:pointer;opacity:0;transform:scale(.85);transition:opacity .2s,transform .2s,background .15s}.epbig:hover{background:#1a1a1fb3}
/* the triangle is drawn on its centre of weight, so it needs no nudge; the stroke rounds its corners */
.epbig svg{width:35px;height:35px;fill:#fff;stroke:#fff;stroke-width:2;stroke-linejoin:round}
.ep.paused .epbig{opacity:1;transform:none}
.epbar{position:absolute;left:0;right:0;bottom:0;padding:34px 16px 10px;background:linear-gradient(transparent,#000c);pointer-events:auto;transition:opacity .25s;-webkit-user-select:none;user-select:none}
.ep.idle .epbar{opacity:0}.ep.idle{cursor:none}
.eptl{position:relative;height:18px;display:flex;align-items:center;cursor:pointer;touch-action:none;outline:none}
.eptrack{position:relative;width:100%;height:6px;border-radius:6px;background:#ffffff33;overflow:hidden;transition:height .12s}
.eptl:hover .eptrack,.ep.seeking .eptrack{height:9px}
.eptrack i{position:absolute;inset:0;transform-origin:0 50%;transform:scaleX(0)}
.epbuf{background:#ffffff40}.epdone{background:var(--p-accent,#7c5cff)}
/* the Echo editor's knob: a ring in the accent colour around the dark panel, a soft ring around it while dragging */.epknob{position:absolute;top:50%;width:16px;height:16px;margin:-8px 0 0 -8px;box-sizing:border-box;border-radius:50%;background:#151518;border:2.5px solid rgb(var(--accent-rgb,124,92,255));box-shadow:0 2px 6px #0007;transform:scale(0);transition:transform .15s ease,box-shadow .15s ease}.ep.seeking .epknob{box-shadow:0 0 0 5px rgba(var(--accent-rgb,124,92,255),.2),0 2px 6px #0007}
.eptl:hover .epknob,.ep.seeking .epknob,.eptl:focus-visible .epknob{transform:scale(1)}
.eptip{position:absolute;bottom:22px;transform:translateX(-50%);background:#16161ae6;border:1px solid #26262c;border-radius:6px;padding:2px 7px;font-size:12.5px;font-weight:600;opacity:0;pointer-events:none;transition:opacity .12s;white-space:nowrap}
.eptl:hover .eptip,.eptk:hover .epvtip,.eptk:focus-visible .epvtip{opacity:1}.eptk{position:relative}.epvtip{left:50%;bottom:30px;font-family:"JetBrains Mono",ui-monospace,monospace;font-variant-numeric:tabular-nums}
.eprow{display:flex;align-items:center;gap:6px;margin-top:4px}
.epb{width:38px;height:38px;border:0;border-radius:10px;background:none;color:#fff;display:grid;place-items:center;cursor:pointer;transition:background .15s}
.epb:hover{background:#ffffff1f}.epb svg{width:22px;height:22px;fill:#fff}
.epb svg .w{fill:none;stroke:#fff;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}
.eptime{font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px;font-weight:600;font-variant-numeric:tabular-nums;color:#f5f5f7;margin-left:6px;white-space:nowrap}.eptime i,.eptime span{font-style:normal;color:#ffffff99;font-weight:400}
.epgrow{flex:1}
.epsp,.eplbl{height:34px;border:0;border-radius:10px;background:none;color:#fff;cursor:pointer;white-space:nowrap;font:inherit;transition:background .15s}.epsp{display:flex;align-items:center;gap:6px;padding:0 10px}.epsp:hover,.eplbl:hover{background:#ffffff14}
.epsp span,.eplbl{font-size:11px;font-weight:600;letter-spacing:1.4px;text-transform:uppercase;color:#ffffffb3}.eplbl{padding:0 6px;min-width:44px}.eplbl:hover{color:#fff}
.epsp b{font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px;font-weight:600;font-variant-numeric:tabular-nums}.epsp.on b{color:var(--ec-link,#9d85ff)}
.epvol{display:flex;align-items:center;gap:2px;margin:0 2px 0 0;padding-right:8px;height:34px;border-radius:10px;transition:background .15s}.epvol:hover{background:#ffffff14}.epvol .eplbl:hover{background:none}
.eptk{display:flex;align-items:center;height:28px;cursor:pointer;touch-action:none;outline:none;border-radius:6px}.eptk:focus-visible{box-shadow:0 0 0 2px var(--p-accent,#7c5cff)}
.eptk svg{display:block;overflow:visible}.eptk path{fill:#ffffff2e;transition:fill .12s}.eptk:hover path{fill:#ffffff42}.epvol .eptk path.on{fill:#ffffffeb}.epvol .eptk.muted path.on{fill:#ffffff52}
.epsm{position:absolute;z-index:3;right:16px;bottom:72px;width:200px;max-width:calc(100% - 32px);max-height:calc(100% - 84px);overflow:auto;scrollbar-width:thin;scrollbar-color:#ffffff38 transparent;box-sizing:border-box;padding:6px;border-radius:14px;background:#18181bb8;-webkit-backdrop-filter:blur(20px) saturate(1.3);backdrop-filter:blur(20px) saturate(1.3);border:1px solid #ffffff24;box-shadow:0 18px 50px #0008;pointer-events:auto;font-family:"Host Grotesk",system-ui,sans-serif}
.epsm.over{bottom:8px;max-height:calc(100% - 16px)}
.epsm p{margin:0;height:30px;line-height:30px;padding:0 10px;font-size:12.5px;font-weight:500;color:#a0a0ab}
.eplist button{display:flex;align-items:center;gap:8px;width:100%;height:32px;padding:0 10px 0 8px;border:0;border-radius:10px;background:none;color:#f5f5f7;font:inherit;font-size:14px;cursor:pointer;transition:background .15s}
.eplist button:hover{background:#ffffff0f}.eplist svg{width:16px;height:16px;fill:none;stroke:var(--ec-link,#9d85ff);stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round;visibility:hidden}
.eplist button.on{color:var(--ec-link,#9d85ff);font-weight:600}.eplist button.on svg{visibility:visible}.eplist em{margin-left:auto;font-style:normal;font-size:12.5px;color:#a0a0ab;font-weight:400}.eplist span{font-variant-numeric:tabular-nums}
.epother{display:flex;align-items:center;gap:6px;margin-top:6px;padding:6px 4px 0 10px;border-top:1px solid #ffffff24}
.epother span{flex:1;font-size:12.5px;color:#a0a0ab}
.epother button{transition:background-color .15s ease,color .15s ease,border-color .15s ease;display:grid;place-items:center;width:28px;height:28px;padding:0;border:0;border-radius:6px;background:#ffffff12;cursor:pointer}.epother button:hover{background:#ffffff24}
.epother button svg{width:14px;height:14px;fill:none;stroke:#f5f5f7;stroke-width:1.8;stroke-linecap:round}
.epother input{width:60px;height:28px;box-sizing:border-box;padding:0 4px;border:1px solid transparent;border-radius:6px;background:none;color:#f5f5f7;font:600 12.5px "JetBrains Mono",ui-monospace,monospace;text-align:center;outline:none}
.epother input:hover{border-color:#ffffff24}.epother input:focus{border-color:var(--p-accent,#7c5cff);background:#1e1e23}
.epline{position:relative;height:26px;margin:0 10px;cursor:pointer;touch-action:none;outline:none}
.epline i,.epline b{position:absolute;left:0;top:11px;height:4px;border-radius:2px}.epline i{right:0;background:#ffffff24}.epline b{background:var(--p-accent,#7c5cff)}.epline:hover b{background:var(--ec-link,#9d85ff)}
.epline u{position:absolute;top:11.5px;width:3px;height:3px;margin-left:-1.5px;border-radius:50%;background:#f5f5f759}
.epline s{position:absolute;top:5px;width:16px;height:16px;margin-left:-8px;border-radius:50%;background:#151518;border:2.5px solid rgb(var(--accent-rgb,124,92,255));box-sizing:border-box;box-shadow:0 2px 6px #0007;transition:box-shadow .15s ease}.epline:active s{box-shadow:0 0 0 5px rgba(var(--accent-rgb,124,92,255),.2),0 2px 6px #0007}
.epline:focus-visible s{outline:2px solid var(--ec-link,#9d85ff);outline-offset:2px}
@media(max-width:520px){.epsp span{display:none}}
/* full screen: the page may be zoomed (--z, big screens), so the screen height is divided back */
.ep:is(:fullscreen,:-webkit-full-screen){border-radius:0;border:0;display:flex;align-items:center}.ep:is(:fullscreen,:-webkit-full-screen) video{max-height:none;width:100%;height:calc(100vh / var(--z, 1));aspect-ratio:auto;object-fit:contain}
.ep.touch .epbig{opacity:0;pointer-events:none;z-index:2;width:50px;height:50px;margin:-25px 0 0 -25px}.ep.touch .epbig svg{width:32px;height:32px}.ep.touch .epbar{padding-top:18px}
.ep.touch:not(.idle) .epbig,.ep.touch.paused .epbig{opacity:1;transform:none;pointer-events:auto}

.ep.touch.idle .epui{pointer-events:none}.ep.touch.idle .epbar{pointer-events:none}
.ep.touch .eptrack{height:8px}.ep.touch .epknob{transform:scale(1)}
.ep.touch .epvol .eptk{display:none}.ep.touch .eptip{display:none}
.ep:-webkit-full-screen{border-radius:0;border:0;width:100%;height:100%}
`;

export const playerCssRoutes = { "GET /player.css": async () => new Response(PLAYER_CSS, { headers: { "content-type": "text/css; charset=utf-8", "cache-control": "public, max-age=3600", "x-content-type-options": "nosniff" } }) };
