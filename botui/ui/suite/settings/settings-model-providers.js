"use strict";
(function () {
  var C = null;
  var S = null;

  function t(key, fallback) { return C.t(key, fallback); }
  function esc(value) { return C.esc(value); }

  var LOGOS = {
    "openai": "<svg aria-hidden=\"true\" focusable=\"false\" fill=\"currentColor\" fill-rule=\"evenodd\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z\"></path></svg>",
    "anthropic": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z\" fill=\"#D97757\" fill-rule=\"nonzero\"></path></svg>",
    "nvidia": "<svg aria-hidden=\"true\" focusable=\"false\" fill=\"#76B900\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M8.948 8.798v-1.43a6.7 6.7 0 0 1 .424-.018c3.922-.124 6.493 3.374 6.493 3.374s-2.774 3.851-5.75 3.851c-.398 0-.787-.062-1.158-.185v-4.346c1.528.185 1.837.857 2.747 2.385l2.04-1.714s-1.492-1.952-4-1.952a6.016 6.016 0 0 0-.796.035m0-4.735v2.138l.424-.027c5.45-.185 9.01 4.47 9.01 4.47s-4.08 4.964-8.33 4.964c-.37 0-.733-.035-1.095-.097v1.325c.3.035.61.062.91.062 3.957 0 6.82-2.023 9.593-4.408.459.371 2.34 1.263 2.73 1.652-2.633 2.208-8.772 3.984-12.253 3.984-.335 0-.653-.018-.971-.053v1.864H24V4.063zm0 10.326v1.131c-3.657-.654-4.673-4.46-4.673-4.46s1.758-1.944 4.673-2.262v1.237H8.94c-1.528-.186-2.73 1.245-2.73 1.245s.68 2.412 2.739 3.11M2.456 10.9s2.164-3.197 6.5-3.533V6.201C4.153 6.59 0 10.653 0 10.653s2.35 6.802 8.948 7.42v-1.237c-4.84-.6-6.492-5.936-6.492-5.936z\"></path></svg>",
    "gemini": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"#3186FF\"></path><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"url(#lobe-icons-gemini-fill-0)\"></path><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"url(#lobe-icons-gemini-fill-1)\"></path><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"url(#lobe-icons-gemini-fill-2)\"></path><defs><linearGradient gradientUnits=\"userSpaceOnUse\" id=\"lobe-icons-gemini-fill-0\" x1=\"7\" x2=\"11\" y1=\"15.5\" y2=\"12\"><stop stop-color=\"#08B962\"></stop><stop offset=\"1\" stop-color=\"#08B962\" stop-opacity=\"0\"></stop></linearGradient><linearGradient gradientUnits=\"userSpaceOnUse\" id=\"lobe-icons-gemini-fill-1\" x1=\"8\" x2=\"11.5\" y1=\"5.5\" y2=\"11\"><stop stop-color=\"#F94543\"></stop><stop offset=\"1\" stop-color=\"#F94543\" stop-opacity=\"0\"></stop></linearGradient><linearGradient gradientUnits=\"userSpaceOnUse\" id=\"lobe-icons-gemini-fill-2\" x1=\"3.5\" x2=\"17.5\" y1=\"13.5\" y2=\"12\"><stop stop-color=\"#FABC12\"></stop><stop offset=\".46\" stop-color=\"#FABC12\" stop-opacity=\"0\"></stop></linearGradient></defs></svg>",
    "xai": "<svg aria-hidden=\"true\" focusable=\"false\" fill=\"currentColor\" fill-rule=\"evenodd\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M6.469 8.776L16.512 23h-4.464L2.005 8.776H6.47zm-.004 7.9l2.233 3.164L6.467 23H2l4.465-6.324zM22 2.582V23h-3.659V7.764L22 2.582zM22 1l-9.952 14.095-2.233-3.163L17.533 1H22z\"></path></svg>",
    "meta": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M6.897 4h-.024l-.031 2.615h.022c1.715 0 3.046 1.357 5.94 6.246l.175.297.012.02 1.62-2.438-.012-.019a48.763 48.763 0 00-1.098-1.716 28.01 28.01 0 00-1.175-1.629C10.413 4.932 8.812 4 6.896 4z\" fill=\"url(#lobe-icons-meta-fill-0)\"></path><path d=\"M6.873 4C4.95 4.01 3.247 5.258 2.02 7.17a4.352 4.352 0 00-.01.017l2.254 1.231.011-.017c.718-1.083 1.61-1.774 2.568-1.785h.021L6.896 4h-.023z\" fill=\"url(#lobe-icons-meta-fill-1)\"></path><path d=\"M2.019 7.17l-.011.017C1.2 8.447.598 9.995.274 11.664l-.005.022 2.534.6.004-.022c.27-1.467.786-2.828 1.456-3.845l.011-.017L2.02 7.17z\" fill=\"url(#lobe-icons-meta-fill-2)\"></path><path d=\"M2.807 12.264l-2.533-.6-.005.022c-.177.918-.267 1.851-.269 2.786v.023l2.598.233v-.023a12.591 12.591 0 01.21-2.44z\" fill=\"url(#lobe-icons-meta-fill-3)\"></path><path d=\"M2.677 15.537a5.462 5.462 0 01-.079-.813v-.022L0 14.468v.024a8.89 8.89 0 00.146 1.652l2.535-.585a4.106 4.106 0 01-.004-.022z\" fill=\"url(#lobe-icons-meta-fill-4)\"></path><path d=\"M3.27 16.89c-.284-.31-.484-.756-.589-1.328l-.004-.021-2.535.585.004.021c.192 1.01.568 1.85 1.106 2.487l.014.017 2.018-1.745a2.106 2.106 0 01-.015-.016z\" fill=\"url(#lobe-icons-meta-fill-5)\"></path><path d=\"M10.78 9.654c-1.528 2.35-2.454 3.825-2.454 3.825-2.035 3.2-2.739 3.917-3.871 3.917a1.545 1.545 0 01-1.186-.508l-2.017 1.744.014.017C2.01 19.518 3.058 20 4.356 20c1.963 0 3.374-.928 5.884-5.33l1.766-3.13a41.283 41.283 0 00-1.227-1.886z\" fill=\"#0082FB\"></path><path d=\"M13.502 5.946l-.016.016c-.4.43-.786.908-1.16 1.416.378.483.768 1.024 1.175 1.63.48-.743.928-1.345 1.367-1.807l.016-.016-1.382-1.24z\" fill=\"url(#lobe-icons-meta-fill-6)\"></path><path d=\"M20.918 5.713C19.853 4.633 18.583 4 17.225 4c-1.432 0-2.637.787-3.723 1.944l-.016.016 1.382 1.24.016-.017c.715-.747 1.408-1.12 2.176-1.12.826 0 1.6.39 2.27 1.075l.015.016 1.589-1.425-.016-.016z\" fill=\"#0082FB\"></path><path d=\"M23.998 14.125c-.06-3.467-1.27-6.566-3.064-8.396l-.016-.016-1.588 1.424.015.016c1.35 1.392 2.277 3.98 2.361 6.971v.023h2.292v-.022z\" fill=\"url(#lobe-icons-meta-fill-7)\"></path><path d=\"M23.998 14.15v-.023h-2.292v.022c.004.14.006.282.006.424 0 .815-.121 1.474-.368 1.95l-.011.022 1.708 1.782.013-.02c.62-.96.946-2.293.946-3.91 0-.083 0-.165-.002-.247z\" fill=\"url(#lobe-icons-meta-fill-8)\"></path><path d=\"M21.344 16.52l-.011.02c-.214.402-.519.67-.917.787l.778 2.462a3.493 3.493 0 00.438-.182 3.558 3.558 0 001.366-1.218l.044-.065.012-.02-1.71-1.784z\" fill=\"url(#lobe-icons-meta-fill-9)\"></path><path d=\"M19.92 17.393c-.262 0-.492-.039-.718-.14l-.798 2.522c.449.153.927.222 1.46.222.492 0 .943-.073 1.352-.215l-.78-2.462c-.167.05-.341.075-.517.073z\" fill=\"url(#lobe-icons-meta-fill-10)\"></path><path d=\"M18.323 16.534l-.014-.017-1.836 1.914.016.017c.637.682 1.246 1.105 1.937 1.337l.797-2.52c-.291-.125-.573-.353-.9-.731z\" fill=\"url(#lobe-icons-meta-fill-11)\"></path><path d=\"M18.309 16.515c-.55-.642-1.232-1.712-2.303-3.44l-1.396-2.336-.011-.02-1.62 2.438.012.02.989 1.668c.959 1.61 1.74 2.774 2.493 3.585l.016.016 1.834-1.914a2.353 2.353 0 01-.014-.017z\" fill=\"url(#lobe-icons-meta-fill-12)\"></path><defs><linearGradient id=\"lobe-icons-meta-fill-0\" x1=\"75.897%\" x2=\"26.312%\" y1=\"89.199%\" y2=\"12.194%\"><stop offset=\".06%\" stop-color=\"#0867DF\"></stop><stop offset=\"45.39%\" stop-color=\"#0668E1\"></stop><stop offset=\"85.91%\" stop-color=\"#0064E0\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-1\" x1=\"21.67%\" x2=\"97.068%\" y1=\"75.874%\" y2=\"23.985%\"><stop offset=\"13.23%\" stop-color=\"#0064DF\"></stop><stop offset=\"99.88%\" stop-color=\"#0064E0\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-2\" x1=\"38.263%\" x2=\"60.895%\" y1=\"89.127%\" y2=\"16.131%\"><stop offset=\"1.47%\" stop-color=\"#0072EC\"></stop><stop offset=\"68.81%\" stop-color=\"#0064DF\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-3\" x1=\"47.032%\" x2=\"52.15%\" y1=\"90.19%\" y2=\"15.745%\"><stop offset=\"7.31%\" stop-color=\"#007CF6\"></stop><stop offset=\"99.43%\" stop-color=\"#0072EC\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-4\" x1=\"52.155%\" x2=\"47.591%\" y1=\"58.301%\" y2=\"37.004%\"><stop offset=\"7.31%\" stop-color=\"#007FF9\"></stop><stop offset=\"100%\" stop-color=\"#007CF6\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-5\" x1=\"37.689%\" x2=\"61.961%\" y1=\"12.502%\" y2=\"63.624%\"><stop offset=\"7.31%\" stop-color=\"#007FF9\"></stop><stop offset=\"100%\" stop-color=\"#0082FB\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-6\" x1=\"34.808%\" x2=\"62.313%\" y1=\"68.859%\" y2=\"23.174%\"><stop offset=\"27.99%\" stop-color=\"#007FF8\"></stop><stop offset=\"91.41%\" stop-color=\"#0082FB\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-7\" x1=\"43.762%\" x2=\"57.602%\" y1=\"6.235%\" y2=\"98.514%\"><stop offset=\"0%\" stop-color=\"#0082FB\"></stop><stop offset=\"99.95%\" stop-color=\"#0081FA\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-8\" x1=\"60.055%\" x2=\"39.88%\" y1=\"4.661%\" y2=\"69.077%\"><stop offset=\"6.19%\" stop-color=\"#0081FA\"></stop><stop offset=\"100%\" stop-color=\"#0080F9\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-9\" x1=\"30.282%\" x2=\"61.081%\" y1=\"59.32%\" y2=\"33.244%\"><stop offset=\"0%\" stop-color=\"#027AF3\"></stop><stop offset=\"100%\" stop-color=\"#0080F9\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-10\" x1=\"20.433%\" x2=\"82.112%\" y1=\"50.001%\" y2=\"50.001%\"><stop offset=\"0%\" stop-color=\"#0377EF\"></stop><stop offset=\"99.94%\" stop-color=\"#0279F1\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-11\" x1=\"40.303%\" x2=\"72.394%\" y1=\"35.298%\" y2=\"57.811%\"><stop offset=\".19%\" stop-color=\"#0471E9\"></stop><stop offset=\"100%\" stop-color=\"#0377EF\"></stop></linearGradient><linearGradient id=\"lobe-icons-meta-fill-12\" x1=\"32.254%\" x2=\"68.003%\" y1=\"19.719%\" y2=\"84.908%\"><stop offset=\"27.65%\" stop-color=\"#0867DF\"></stop><stop offset=\"100%\" stop-color=\"#0471E9\"></stop></linearGradient></defs></svg>",
    "mistral": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M3.428 3.4h3.429v3.428H3.428V3.4zm13.714 0h3.43v3.428h-3.43V3.4z\" fill=\"gold\"></path><path d=\"M3.428 6.828h6.857v3.429H3.429V6.828zm10.286 0h6.857v3.429h-6.857V6.828z\" fill=\"#FFAF00\"></path><path d=\"M3.428 10.258h17.144v3.428H3.428v-3.428z\" fill=\"#FF8205\"></path><path d=\"M3.428 13.686h3.429v3.428H3.428v-3.428zm6.858 0h3.429v3.428h-3.429v-3.428zm6.856 0h3.43v3.428h-3.43v-3.428z\" fill=\"#FA500F\"></path><path d=\"M0 17.114h10.286v3.429H0v-3.429zm13.714 0H24v3.429H13.714v-3.429z\" fill=\"#E10500\"></path></svg>",
    "deepseek": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M23.748 4.482c-.254-.124-.364.113-.512.234-.051.039-.094.09-.137.136-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.156-.708-.311-.955-.65-.172-.241-.219-.51-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.093.172.187.129.323-.082.28-.18.552-.266.833-.055.179-.137.217-.329.14a5.526 5.526 0 01-1.736-1.18c-.857-.828-1.631-1.742-2.597-2.458a11.365 11.365 0 00-.689-.471c-.985-.957.13-1.743.388-1.836.27-.098.093-.432-.779-.428-.872.004-1.67.295-2.687.684a3.055 3.055 0 01-.465.137 9.597 9.597 0 00-2.883-.102c-1.885.21-3.39 1.102-4.497 2.623C.082 8.606-.231 10.684.152 12.85c.403 2.284 1.569 4.175 3.36 5.653 1.858 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.133-.284 4.994-1.86.47.234.962.327 1.78.397.63.059 1.236-.03 1.705-.128.735-.156.684-.837.419-.961-2.155-1.004-1.682-.595-2.113-.926 1.096-1.296 2.746-2.642 3.392-7.003.05-.347.007-.565 0-.845-.004-.17.035-.237.23-.256a4.173 4.173 0 001.545-.475c1.396-.763 1.96-2.015 2.093-3.517.02-.23-.004-.467-.247-.588zM11.581 18c-2.089-1.642-3.102-2.183-3.52-2.16-.392.024-.321.471-.235.763.09.288.207.486.371.739.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.167-1.361-.802-2.5-1.86-3.301-3.307-.774-1.393-1.224-2.887-1.298-4.482-.02-.386.093-.522.477-.592a4.696 4.696 0 011.529-.039c2.132.312 3.946 1.265 5.468 2.774.868.86 1.525 1.887 2.202 2.891.72 1.066 1.494 2.082 2.48 2.914.348.292.625.514.891.677-.802.09-2.14.11-3.054-.614zm1-6.44a.306.306 0 01.415-.287.302.302 0 01.2.288.306.306 0 01-.31.307.303.303 0 01-.304-.308zm3.11 1.596c-.2.081-.399.151-.59.16a1.245 1.245 0 01-.798-.254c-.274-.23-.47-.358-.552-.758a1.73 1.73 0 01.016-.588c.07-.327-.008-.537-.239-.727-.187-.156-.426-.199-.688-.199a.559.559 0 01-.254-.078c-.11-.054-.2-.19-.114-.358.028-.054.16-.186.192-.21.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.391.451.462.576.685.914.176.265.336.537.445.848.067.195-.019.354-.25.452z\" fill=\"#4D6BFE\"></path></svg>",
    "qwen": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M12.604 1.34c.393.69.784 1.382 1.174 2.075a.18.18 0 00.157.091h5.552c.174 0 .322.11.446.327l1.454 2.57c.19.337.24.478.024.837-.26.43-.513.864-.76 1.3l-.367.658c-.106.196-.223.28-.04.512l2.652 4.637c.172.301.111.494-.043.77-.437.785-.882 1.564-1.335 2.34-.159.272-.352.375-.68.37-.777-.016-1.552-.01-2.327.016a.099.099 0 00-.081.05 575.097 575.097 0 01-2.705 4.74c-.169.293-.38.363-.725.364-.997.003-2.002.004-3.017.002a.537.537 0 01-.465-.271l-1.335-2.323a.09.09 0 00-.083-.049H4.982c-.285.03-.553-.001-.805-.092l-1.603-2.77a.543.543 0 01-.002-.54l1.207-2.12a.198.198 0 000-.197 550.951 550.951 0 01-1.875-3.272l-.79-1.395c-.16-.31-.173-.496.095-.965.465-.813.927-1.625 1.387-2.436.132-.234.304-.334.584-.335a338.3 338.3 0 012.589-.001.124.124 0 00.107-.063l2.806-4.895a.488.488 0 01.422-.246c.524-.001 1.053 0 1.583-.006L11.704 1c.341-.003.724.032.9.34zm-3.432.403a.06.06 0 00-.052.03L6.254 6.788a.157.157 0 01-.135.078H3.253c-.056 0-.07.025-.041.074l5.81 10.156c.025.042.013.062-.034.063l-2.795.015a.218.218 0 00-.2.116l-1.32 2.31c-.044.078-.021.118.068.118l5.716.008c.046 0 .08.02.104.061l1.403 2.454c.046.081.092.082.139 0l5.006-8.76.783-1.382a.055.055 0 01.096 0l1.424 2.53a.122.122 0 00.107.062l2.763-.02a.04.04 0 00.035-.02.041.041 0 000-.04l-2.9-5.086a.108.108 0 010-.113l.293-.507 1.12-1.977c.024-.041.012-.062-.035-.062H9.2c-.059 0-.073-.026-.043-.077l1.434-2.505a.107.107 0 000-.114L9.225 1.774a.06.06 0 00-.053-.031zm6.29 8.02c.046 0 .058.02.034.06l-.832 1.465-2.613 4.585a.056.056 0 01-.05.029.058.058 0 01-.05-.029L8.498 9.841c-.02-.034-.01-.052.028-.054l.216-.012 6.722-.012z\" fill=\"url(#lobe-icons-qwen-fill)\" fill-rule=\"nonzero\"></path><defs><linearGradient id=\"lobe-icons-qwen-fill\" x1=\"0%\" x2=\"100%\" y1=\"0%\" y2=\"0%\"><stop offset=\"0%\" stop-color=\"#6336E7\" stop-opacity=\".84\"></stop><stop offset=\"100%\" stop-color=\"#6F69F7\" stop-opacity=\".84\"></stop></linearGradient></defs></svg>",
    "kimi": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M21.846 0a1.923 1.923 0 110 3.846H20.15a.226.226 0 01-.227-.226V1.923C19.923.861 20.784 0 21.846 0z\" fill=\"#1783FF\"></path><path d=\"M11.065 11.199l7.257-7.2c.137-.136.06-.41-.116-.41H14.3a.164.164 0 00-.117.051l-7.82 7.756c-.122.12-.302.013-.302-.179V3.82c0-.127-.083-.23-.185-.23H3.186c-.103 0-.186.103-.186.23V19.77c0 .128.083.23.186.23h2.69c.103 0 .186-.102.186-.23v-3.25c0-.069.025-.135.069-.178l2.424-2.406a.158.158 0 01.205-.023l6.484 4.772a7.677 7.677 0 003.453 1.283c.108.012.2-.095.2-.23v-3.06c0-.117-.07-.212-.164-.227a5.028 5.028 0 01-2.027-.807l-5.613-4.064c-.117-.078-.132-.279-.028-.381z\" fill=\"#fff\"></path></svg>",
    "zhipu": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M11.991 23.503a.24.24 0 00-.244.248.24.24 0 00.244.249.24.24 0 00.245-.249.24.24 0 00-.22-.247l-.025-.001zM9.671 5.365a1.697 1.697 0 011.099 2.132l-.071.172-.016.04-.018.054c-.07.16-.104.32-.104.498-.035.71.47 1.279 1.186 1.314h.366c1.309.053 2.338 1.173 2.286 2.523-.052 1.332-1.152 2.38-2.478 2.327h-.174c-.715.018-1.274.64-1.239 1.368 0 .124.018.23.053.337.209.373.54.658.96.8.75.23 1.517-.125 1.9-.782l.018-.035c.402-.64 1.17-.96 1.92-.711.854.284 1.378 1.226 1.099 2.167a1.661 1.661 0 01-2.077 1.102 1.711 1.711 0 01-.907-.711l-.017-.035c-.2-.323-.463-.58-.851-.711l-.056-.018a1.646 1.646 0 00-1.954.746 1.66 1.66 0 01-1.065.764 1.677 1.677 0 01-1.989-1.279c-.209-.906.332-1.83 1.257-2.043a1.51 1.51 0 01.296-.035h.018c.68-.071 1.151-.622 1.116-1.333a1.307 1.307 0 00-.227-.693 2.515 2.515 0 01-.366-1.403 2.39 2.39 0 01.366-1.208c.14-.195.21-.444.227-.693.018-.71-.506-1.261-1.186-1.332l-.07-.018a1.43 1.43 0 01-.299-.07l-.05-.019a1.7 1.7 0 01-1.047-2.114 1.68 1.68 0 012.094-1.101zm-5.575 10.11c.26-.264.639-.367.994-.27.355.096.633.379.728.74.095.362-.007.748-.267 1.013-.402.41-1.053.41-1.455 0a1.062 1.062 0 010-1.482zm14.845-.294c.359-.09.738.024.992.297.254.274.344.665.237 1.025-.107.36-.396.634-.756.718-.551.128-1.1-.22-1.23-.781a1.05 1.05 0 01.757-1.26zm-.064-4.39c.314.32.49.753.49 1.206 0 .452-.176.886-.49 1.206-.315.32-.74.5-1.185.5-.444 0-.87-.18-1.184-.5a1.727 1.727 0 010-2.412 1.654 1.654 0 012.369 0zm-11.243.163c.364.484.447 1.128.218 1.691a1.665 1.665 0 01-2.188.923c-.855-.36-1.26-1.358-.907-2.228a1.68 1.68 0 011.33-1.038c.593-.08 1.183.169 1.547.652zm11.545-4.221c.368 0 .708.2.892.524.184.324.184.724 0 1.048a1.026 1.026 0 01-.892.524c-.568 0-1.03-.47-1.03-1.048 0-.579.462-1.048 1.03-1.048zm-14.358 0c.368 0 .707.2.891.524.184.324.184.724 0 1.048a1.026 1.026 0 01-.891.524c-.569 0-1.03-.47-1.03-1.048 0-.579.461-1.048 1.03-1.048zm10.031-1.475c.925 0 1.675.764 1.675 1.706s-.75 1.705-1.675 1.705-1.674-.763-1.674-1.705c0-.942.75-1.706 1.674-1.706zm-2.626-.684c.362-.082.653-.356.761-.718a1.062 1.062 0 00-.238-1.028 1.017 1.017 0 00-.996-.294c-.547.14-.881.7-.752 1.257.13.558.675.907 1.225.783zm0 16.876c.359-.087.644-.36.75-.72a1.062 1.062 0 00-.237-1.019 1.018 1.018 0 00-.985-.301 1.037 1.037 0 00-.762.717c-.108.361-.017.754.239 1.028.245.263.606.377.953.305l.043-.01zM17.19 3.5a.631.631 0 00.628-.64c0-.355-.279-.64-.628-.64a.631.631 0 00-.628.64c0 .355.28.64.628.64zm-10.38 0a.631.631 0 00.628-.64c0-.355-.28-.64-.628-.64a.631.631 0 00-.628.64c0 .355.279.64.628.64zm-5.182 7.852a.631.631 0 00-.628.64c0 .354.28.639.628.639a.63.63 0 00.627-.606l.001-.034a.62.62 0 00-.628-.64zm5.182 9.13a.631.631 0 00-.628.64c0 .355.279.64.628.64a.631.631 0 00.628-.64c0-.355-.28-.64-.628-.64zm10.38.018a.631.631 0 00-.628.64c0 .355.28.64.628.64a.631.631 0 00.628-.64c0-.355-.279-.64-.628-.64zm5.182-9.148a.631.631 0 00-.628.64c0 .354.279.639.628.639a.631.631 0 00.628-.64c0-.355-.28-.64-.628-.64zm-.384-4.992a.24.24 0 00.244-.249.24.24 0 00-.244-.249.24.24 0 00-.244.249c0 .142.122.249.244.249zM11.991.497a.24.24 0 00.245-.248A.24.24 0 0011.99 0a.24.24 0 00-.244.249c0 .133.108.236.223.247l.021.001zM2.011 6.36a.24.24 0 00.245-.249.24.24 0 00-.244-.249.24.24 0 00-.244.249.24.24 0 00.244.249zm0 11.263a.24.24 0 00-.243.248.24.24 0 00.244.249.24.24 0 00.244-.249.252.252 0 00-.244-.248zm19.995-.018a.24.24 0 00-.245.248.24.24 0 00.245.25.24.24 0 00.244-.25.252.252 0 00-.244-.248z\" fill=\"#3859FF\" fill-rule=\"nonzero\"></path></svg>",
    "hunyuan": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><circle cx=\"12\" cy=\"12\" fill=\"#0055E9\" r=\"12\"></circle><path d=\"M12 0c.518 0 1.028.033 1.528.096A6.188 6.188 0 0112.12 12.28l-.12.001c-2.99 0-5.242 2.179-5.554 5.11-.223 2.086.353 4.412 2.242 6.146C3.672 22.1 0 17.479 0 12 0 5.373 5.373 0 12 0z\" fill=\"#A8DFF5\"></path><path d=\"M5.286 5a2.438 2.438 0 01.682 3.38c-3.962 5.966-3.215 10.743 2.648 15.136C3.636 22.056 0 17.452 0 12c0-1.787.39-3.482 1.09-5.006.253-.435.525-.872.817-1.311A2.438 2.438 0 015.286 5z\" fill=\"#0055E9\"></path><path d=\"M12.98.04c.272.021.543.053.81.093.583.106 1.117.254 1.538.44 6.638 2.927 8.07 10.052 1.748 15.642a4.125 4.125 0 01-5.822-.358c-1.51-1.706-1.3-4.184.357-5.822.858-.848 3.108-1.223 4.045-2.441 1.257-1.634 2.122-6.009-2.523-7.506L12.98.039z\" fill=\"#00BCFF\"></path><path d=\"M13.528.096A6.187 6.187 0 0112 12.281a5.75 5.75 0 00-1.71.255c.147-.905.595-1.784 1.321-2.501.858-.848 3.108-1.223 4.045-2.441 1.27-1.651 2.14-6.104-2.676-7.554.184.014.367.033.548.056z\" fill=\"#ECECEE\"></path></svg>",
    "minimax": "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><defs><linearGradient id=\"lobe-icons-minimax-fill\" x1=\"0%\" x2=\"100.182%\" y1=\"50.057%\" y2=\"50.057%\"><stop offset=\"0%\" stop-color=\"#E2167E\"></stop><stop offset=\"100%\" stop-color=\"#FE603C\"></stop></linearGradient></defs><path d=\"M16.278 2c1.156 0 2.093.927 2.093 2.07v12.501a.74.74 0 00.744.709.74.74 0 00.743-.709V9.099a2.06 2.06 0 012.071-2.049A2.06 2.06 0 0124 9.1v6.561a.649.649 0 01-.652.645.649.649 0 01-.653-.645V9.1a.762.762 0 00-.766-.758.762.762 0 00-.766.758v7.472a2.037 2.037 0 01-2.048 2.026 2.037 2.037 0 01-2.048-2.026v-12.5a.785.785 0 00-.788-.753.785.785 0 00-.789.752l-.001 15.904A2.037 2.037 0 0113.441 22a2.037 2.037 0 01-2.048-2.026V18.04c0-.356.292-.645.652-.645.36 0 .652.289.652.645v1.934c0 .263.142.506.372.638.23.131.514.131.744 0a.734.734 0 00.372-.638V4.07c0-1.143.937-2.07 2.093-2.07zm-5.674 0c1.156 0 2.093.927 2.093 2.07v11.523a.648.648 0 01-.652.645.648.648 0 01-.652-.645V4.07a.785.785 0 00-.789-.78.785.785 0 00-.789.78v14.013a2.06 2.06 0 01-2.07 2.048 2.06 2.06 0 01-2.071-2.048V9.1a.762.762 0 00-.766-.758.762.762 0 00-.766.758v3.8a2.06 2.06 0 01-2.071 2.049A2.06 2.06 0 010 12.9v-1.378c0-.357.292-.646.652-.646.36 0 .653.29.653.646V12.9c0 .418.343.757.766.757s.766-.339.766-.757V9.099a2.06 2.06 0 012.07-2.048 2.06 2.06 0 012.071 2.048v8.984c0 .419.343.758.767.758.423 0 .766-.339.766-.758V4.07c0-1.143.937-2.07 2.093-2.07z\" fill=\"url(#lobe-icons-minimax-fill)\" fill-rule=\"nonzero\"></path></svg>",
    "openrouter": "<svg aria-hidden=\"true\" focusable=\"false\" fill=\"currentColor\" fill-rule=\"evenodd\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M16.804 1.957l7.22 4.105v.087L16.73 10.21l.017-2.117-.821-.03c-1.059-.028-1.611.002-2.268.11-1.064.175-2.038.577-3.147 1.352L8.345 11.03c-.284.195-.495.336-.68.455l-.515.322-.397.234.385.23.53.338c.476.314 1.17.796 2.701 1.866 1.11.775 2.083 1.177 3.147 1.352l.3.045c.694.091 1.375.094 2.825.033l.022-2.159 7.22 4.105v.087L16.589 22l.014-1.862-.635.022c-1.386.042-2.137.002-3.138-.162-1.694-.28-3.26-.926-4.881-2.059l-2.158-1.5a21.997 21.997 0 00-.755-.498l-.467-.28a55.927 55.927 0 00-.76-.43C2.908 14.73.563 14.116 0 14.116V9.888l.14.004c.564-.007 2.91-.622 3.809-1.124l1.016-.58.438-.274c.428-.28 1.072-.726 2.686-1.853 1.621-1.133 3.186-1.78 4.881-2.059 1.152-.19 1.974-.213 3.814-.138l.02-1.907z\"></path></svg>",
    "groq": "<svg aria-hidden=\"true\" focusable=\"false\" fill=\"currentColor\" fill-rule=\"evenodd\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M12.036 2c-3.853-.035-7 3-7.036 6.781-.035 3.782 3.055 6.872 6.908 6.907h2.42v-2.566h-2.292c-2.407.028-4.38-1.866-4.408-4.23-.029-2.362 1.901-4.298 4.308-4.326h.1c2.407 0 4.358 1.915 4.365 4.278v6.305c0 2.342-1.944 4.25-4.323 4.279a4.375 4.375 0 01-3.033-1.252l-1.851 1.818A7 7 0 0012.029 22h.092c3.803-.056 6.858-3.083 6.879-6.816v-6.5C18.907 4.963 15.817 2 12.036 2z\"></path></svg>",
  };

  var P = [
    { id: "openai", name: "OpenAI", co: "OpenAI", dk: "mdl-prov-desc-openai", de: "GPT models",
      url: "https://api.openai.com/v1/chat/completions", models: ["gpt-5.6-sol", "gpt-5-mini"],
      keys: "https://platform.openai.com/api-keys", list: "https://platform.openai.com/docs/models" },
    { id: "anthropic", name: "Anthropic", co: "Claude", dk: "mdl-prov-desc-anthropic", de: "Claude Opus, Sonnet and Haiku",
      url: "https://api.anthropic.com", models: ["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5"],
      keys: "https://console.anthropic.com/settings/keys", list: "https://docs.anthropic.com/en/docs/about-claude/models" },
    { id: "gemini", name: "Google Gemini", co: "Google", dk: "mdl-prov-desc-gemini", de: "Gemini through Google AI Studio",
      url: "https://generativelanguage.googleapis.com", test: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
      models: ["gemini-3.5-flash", "gemini-2.5-pro"], keys: "https://aistudio.google.com/apikey",
      list: "https://ai.google.dev/gemini-api/docs/models" },
    { id: "xai", name: "xAI", co: "Grok", dk: "mdl-prov-desc-xai", de: "Grok models",
      url: "https://api.x.ai/v1/chat/completions", models: ["grok-4"],
      keys: "https://console.x.ai", list: "https://docs.x.ai/docs/models" },
    { id: "meta", name: "Meta Llama", co: "Meta", dk: "mdl-prov-desc-meta", de: "Llama through Meta's API",
      url: "https://api.llama.com/compat/v1/chat/completions", models: ["Llama-4-Maverick-17B-128E-Instruct-FP8"],
      keys: "https://llama.developer.meta.com", list: "https://llama.developer.meta.com/docs/models" },
    { id: "mistral", name: "Mistral AI", co: "Mistral", dk: "mdl-prov-desc-mistral", de: "Mistral Large and Small (Europe)",
      url: "https://api.mistral.ai/v1/chat/completions", models: ["mistral-large-latest", "mistral-small-latest"],
      keys: "https://console.mistral.ai/api-keys", list: "https://docs.mistral.ai/getting-started/models/" },
    { id: "deepseek", name: "DeepSeek", co: "DeepSeek", dk: "mdl-prov-desc-deepseek", de: "DeepSeek Chat and Reasoner",
      url: "https://api.deepseek.com/chat/completions", models: ["deepseek-chat", "deepseek-reasoner"],
      keys: "https://platform.deepseek.com/api_keys", list: "https://api-docs.deepseek.com/quick_start/pricing" },
    { id: "qwen", name: "Qwen", co: "Alibaba Cloud", dk: "mdl-prov-desc-qwen", de: "Qwen through Model Studio",
      url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/chat/completions", models: ["qwen-plus", "qwen-max"],
      keys: "https://modelstudio.console.alibabacloud.com/", list: "https://www.alibabacloud.com/help/en/model-studio/models" },
    { id: "kimi", name: "Kimi", co: "Moonshot AI", dk: "mdl-prov-desc-kimi", de: "Kimi models",
      url: "https://api.moonshot.ai/v1/chat/completions", models: ["kimi-latest"],
      keys: "https://platform.moonshot.ai/console/api-keys", list: "https://platform.moonshot.ai/docs" },
    { id: "zhipu", name: "GLM", co: "Zhipu (Z.ai)", dk: "mdl-prov-desc-zhipu", de: "GLM models",
      url: "https://api.z.ai/api/paas/v4/chat/completions", models: ["glm-5.2", "glm-4.6"],
      keys: "https://z.ai/manage-apikey/apikey-list", list: "https://docs.z.ai" },
    { id: "hunyuan", name: "Hunyuan", co: "Tencent Cloud", dk: "mdl-prov-desc-hunyuan", de: "Hunyuan models",
      url: "https://api.hunyuan.cloud.tencent.com/v1/chat/completions", models: ["hunyuan-turbos-latest"],
      keys: "https://console.cloud.tencent.com/hunyuan/api-key", list: "https://cloud.tencent.com/document/product/1729" },
    { id: "minimax", name: "MiniMax", co: "MiniMax", dk: "mdl-prov-desc-minimax", de: "MiniMax models",
      url: "https://api.minimax.io/v1/chat/completions", models: ["MiniMax-M2"],
      keys: "https://www.minimax.io/platform", list: "https://www.minimax.io/platform/document" },
    { id: "openrouter", name: "OpenRouter", co: "OpenRouter", dk: "mdl-prov-desc-openrouter", de: "Hundreds of models with one key",
      url: "https://openrouter.ai/api/v1/chat/completions", models: ["openrouter/auto"],
      keys: "https://openrouter.ai/keys", list: "https://openrouter.ai/models" },
    { id: "groq", name: "Groq", co: "Groq", dk: "mdl-prov-desc-groq", de: "Open models with very fast answers",
      url: "https://api.groq.com/openai/v1/chat/completions", models: ["llama-3.3-70b-versatile"],
      keys: "https://console.groq.com/keys", list: "https://console.groq.com/docs/models" }
  ];

  function reason(code) {
    var e = String(code || "");
    if (/40[13]$/.test(e)) return t("mdl-err-key-refused", "the key was refused");
    if (/400$/.test(e)) return t("mdl-err-provider-refused", "the provider refused the request: check the key and the model");
    if (/404$/.test(e)) return t("mdl-err-not-found", "model or address not found");
    if (/429$/.test(e)) return t("mdl-err-limit", "usage limit reached");
    if (e === "connection_refused" || e === "request_failed") return t("mdl-err-no-answer", "the server did not answer");
    if (e === "timeout") return t("mdl-err-timeout", "the server took too long");
    return e;
  }

  function host(value) {
    try { return new URL(value).hostname; } catch (e) { return ""; }
  }

  function logo(id) {
    var svg = LOGOS[id];
    if (svg) return '<span class="gb-prov-logo">' + svg + "</span>";
    return '<span class="gb-prov-logo gb-prov-logo--org"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">' +
      '<rect x="3" y="4" width="18" height="7" rx="1.5"/><rect x="3" y="13" width="18" height="7" rx="1.5"/>' +
      '<path d="M7 7.5h.01M7 16.5h.01"/></svg></span>';
  }

  function current() {
    var cfg = S.cfg;
    if (!cfg || cfg.mode !== "own_key") return null;
    var h = String(cfg.endpoint_host || host(cfg.endpoint || "")).toLowerCase();
    for (var i = 0; i < P.length; i++) {
      if (host(P[i].url).toLowerCase() === h) return P[i];
    }
    return { id: "org" };
  }

  function renderList(el, filter) {
    var cur = current();
    var q = String(filter || "").trim().toLowerCase();
    var rows = P.filter(function (p) {
      return !q || (p.name + " " + p.co + " " + t(p.dk, p.de)).toLowerCase().indexOf(q) >= 0;
    }).map(function (p) {
      var on = cur && cur.id === p.id;
      return '<div class="gb-prov-row' + (on ? " is-on" : "") + '" data-prov="' + p.id + '">' + logo(p.id) +
        '<div class="gb-prov-text"><div class="gb-prov-name">' + esc(p.name) +
        (p.co !== p.name ? ' <span class="gb-prov-co">' + esc(p.co) + "</span>" : "") +
        (on ? ' <span class="gb-prov-badge">' + esc(t("mdl-active", "In use")) + "</span>" : "") + "</div>" +
        '<div class="gb-prov-desc">' + esc(t(p.dk, p.de)) + " · " + esc(host(p.url)) + "</div></div>" +
        '<button type="button" class="btn-secondary btn-sm gb-prov-btn" data-prov="' + p.id + '">' +
        esc(t("mdl-prov-connect", "Connect")) + "</button></div>";
    }).join("");
    var list = el.querySelector(".gb-prov-list");
    list.innerHTML = rows || '<p class="mdl-hint gb-prov-none">' + esc(t("mdl-prov-none", "No provider by that name.")) + "</p>";
    list.querySelectorAll(".gb-prov-row").forEach(function (r) {
      r.addEventListener("click", function () { renderSetup(el, r.getAttribute("data-prov")); });
    });
  }

  function renderOwnKey(el) {
    var cur = current();
    var search = t("mdl-prov-search", "Search providers");
    el.innerHTML = '<div class="gb-prov">' +
      '<p class="mdl-hint">' + esc(t("mdl-prov-intro", "Pick the provider. The address fills itself in; you only choose the model and paste the key.")) + "</p>" +
      '<label class="gb-prov-search"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
      '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>' +
      '<input type="search" id="gbProvSearch" placeholder="' + esc(search) + '" aria-label="' + esc(search) + '"/></label>' +
      '<div class="gb-prov-list" role="list"></div>' +
      '<div class="gb-prov-row gb-prov-org' + (cur && cur.id === "org" ? " is-on" : "") + '" data-prov="org">' + logo("org") +
      '<div class="gb-prov-text"><div class="gb-prov-name">' + esc(t("mdl-prov-org-title", "Your organization's server")) +
      (cur && cur.id === "org" ? ' <span class="gb-prov-badge">' + esc(t("mdl-active", "In use")) + "</span>" : "") + "</div>" +
      '<div class="gb-prov-desc">' + esc(t("mdl-prov-org-desc", "Any server compatible with the OpenAI API (vLLM, Ollama, LM Studio, Azure…)")) + "</div></div>" +
      '<button type="button" class="btn-secondary btn-sm gb-prov-btn">' + esc(t("mdl-prov-add", "Add")) + "</button></div></div>";
    renderList(el, "");
    var s = el.querySelector("#gbProvSearch");
    s.addEventListener("input", function () { renderList(el, s.value); });
    el.querySelector(".gb-prov-org").addEventListener("click", function () { renderSetup(el, "org"); });
  }

  function renderSetup(el, id) {
    var p = P.filter(function (x) { return x.id === id; })[0] || null;
    var cfg = S.cfg || {};
    var cur = current();
    var same = !!(cur && cur.id === id);
    var savedModel = same && cfg.model ? cfg.model : "";
    var savedEndpoint = same ? (cfg.endpoint || cfg.endpoint_host || "") : "";
    var storedKey = !!(same && (cfg.has_key || cfg.has_account_key));
    var models = p ? p.models.slice() : [];
    if (savedModel && models.indexOf(savedModel) < 0) models.unshift(savedModel);
    var initial = savedModel || models[0] || "__other";
    var opts = models.map(function (m) {
      return '<option value="' + esc(m) + '"' + (m === initial ? " selected" : "") + ">" + esc(m) + "</option>";
    }).join("") + '<option value="__other"' + (initial === "__other" ? " selected" : "") + ">" +
      esc(t("mdl-prov-other", "Other model…")) + "</option>";
    function link(href, key, fallback) {
      return '<a class="gb-prov-link" href="' + esc(href) + '" target="_blank" rel="noopener">' + esc(t(key, fallback)) + " ↗</a>";
    }
    var sent = !p ? t("mdl-prov-key-opt", "Leave empty if the server needs no key.")
      : (storedKey ? t("mdl-prov-key-again", "A key is stored. Paste the key again to save.")
      : t("mdl-prov-sent", "What you write and attach goes to %h, outside this computer.").replace("%h", host(p.url)));
    el.innerHTML = '<div class="gb-prov gb-prov-setup">' +
      '<button type="button" class="btn-secondary btn-sm gb-prov-back">‹ ' + esc(t("mdl-prov-back", "All providers")) + "</button>" +
      '<div class="gb-prov-head">' + logo(id) + "<div><div class=\"gb-prov-title\">" +
      esc(p ? p.name : t("mdl-prov-org-title", "Your organization's server")) + "</div>" +
      '<div class="gb-prov-desc">' + esc(p ? t(p.dk, p.de) : t("mdl-prov-org-desc", "Any server compatible with the OpenAI API (vLLM, Ollama, LM Studio, Azure…)")) + "</div></div></div>" +
      '<div class="gb-set-form">' +
      '<label class="mdl-label" for="gbProvUrl">' + esc(t("mdl-prov-address", "Address")) +
      (p ? ' <small>(' + esc(t("mdl-prov-auto", "automatic")) + ")</small>" : "") + "</label>" +
      (p ? '<div class="gb-prov-url" id="gbProvUrl">' + esc(p.url) + "</div>"
      : '<input class="mdl-input" id="gbProvUrl" placeholder="' + esc(t("mdl-prov-url-ph", "https://server.example/v1/chat/completions")) +
        '" aria-label="' + esc(t("mdl-prov-address", "Address")) + '"' +
        (savedEndpoint ? ' value="' + esc(savedEndpoint) + '"' : "") + "/>") +
      '<label class="mdl-label" for="gbProvModel">' + esc(t("mdl-model", "Model")) +
      (p ? " " + link(p.list, "mdl-prov-model-list", "Model list") : "") + "</label>" +
      '<div class="gb-prov-model-row">' +
      '<select class="mdl-input" id="gbProvModel" aria-label="' + esc(t("mdl-model", "Model")) + '">' + opts + "</select>" +
      '<button type="button" class="btn-secondary btn-sm" id="gbProvModelFetch">' +
      esc(t("mdl-km-fetch", "Fetch models")) + "</button></div>" +
      '<input class="mdl-input" id="gbProvModelOther" placeholder="' + esc(t("mdl-prov-other-ph", "Exact model name")) +
      '" aria-label="' + esc(t("mdl-model", "Model")) + '"' +
      (initial === "__other" ? ' value="' + esc(savedModel) + '"' : ' hidden value="' + esc(savedModel) + '"') + "/>" +
      '<p class="mdl-hint gb-prov-model-hint" id="gbProvModelHint" role="status" aria-live="polite"></p>' +
      '<label class="mdl-label" for="gbProvKey">' + esc(t("mdl-key", "API key")) +
      (p ? " " + link(p.keys, "mdl-prov-get-key", "Where to get the key") : "") + "</label>" +
      '<input class="mdl-input" id="gbProvKey" type="password" autocomplete="off" placeholder="' +
      esc(t("mdl-prov-key-ph", "Paste the key here")) + '" aria-label="' + esc(t("mdl-key", "API key")) + '"/>' +
      '<p class="mdl-hint">' + esc(sent) + "</p>" +
      '<div class="mdl-actions">' +
      '<button type="button" class="btn-secondary btn-sm" id="gbProvTest">' + esc(t("mdl-prov-test", "Test connection")) + "</button>" +
      '<button type="button" class="btn-primary btn-sm" id="gbProvSave">' + esc(t("mdl-prov-use", "Use this provider")) + "</button>" +
      '</div><div id="gbProvMsg" class="gb-prov-msg" role="status" aria-live="polite"></div></div>' +
      '<div id="gbProvKeyModels"></div></div>';

    el.querySelector(".gb-prov-back").addEventListener("click", function () { renderOwnKey(el); });
    var sel = el.querySelector("#gbProvModel"), other = el.querySelector("#gbProvModelOther");
    if (sel) {
      try { sel.value = initial; } catch (e) { /* stub DOM */ }
    }
    var fetchBtn = el.querySelector("#gbProvModelFetch");
    var modelHint = el.querySelector("#gbProvModelHint");
    var loadSeq = 0;
    function setModelHint(text, cls) {
      if (!modelHint) return;
      modelHint.textContent = text || "";
      modelHint.className = "mdl-hint gb-prov-model-hint" + (cls ? " " + cls : "");
    }
    function renderOptions(list, selected) {
      var merged = list.slice();
      if (savedModel && merged.indexOf(savedModel) < 0) merged.push(savedModel);
      var currentSel = selected || sel.value;
      if (currentSel && currentSel !== "__other" && merged.indexOf(currentSel) < 0) merged.unshift(currentSel);
      if (!merged.length) {
        sel.innerHTML = '<option value="__other" selected>' + esc(t("mdl-prov-other", "Other model…")) + "</option>";
        try { sel.value = "__other"; } catch (e) { /* stub DOM */ }
        other.hidden = false;
        return;
      }
      var manual = other && other.value ? other.value.trim() : "";
      var keepOther = currentSel === "__other" && manual !== "";
      var picked = keepOther ? "__other"
        : (currentSel && currentSel !== "__other" && merged.indexOf(currentSel) >= 0 ? currentSel
          : (savedModel && merged.indexOf(savedModel) >= 0 ? savedModel : merged[0]));
      sel.innerHTML = merged.map(function (m) {
        return '<option value="' + esc(m) + '"' + (m === picked ? " selected" : "") + ">" + esc(m) + "</option>";
      }).join("") + '<option value="__other"' + (picked === "__other" ? " selected" : "") + ">" +
        esc(t("mdl-prov-other", "Other model…")) + "</option>";
      try { sel.value = picked; } catch (e) { /* stub DOM */ }
      other.hidden = picked !== "__other";
    }
    if (sel) {
      sel.addEventListener("change", function () {
        other.hidden = sel.value !== "__other";
        if (!other.hidden) other.focus();
      });
    }
    function read() {
      var url = p ? p.url : el.querySelector("#gbProvUrl").value.trim();
      var model = sel && sel.value !== "__other" ? sel.value : other.value.trim();
      return { url: url, test: (p && p.test) || url, model: model, key: el.querySelector("#gbProvKey").value.trim() };
    }
    function say(cls, text) {
      el.querySelector("#gbProvMsg").innerHTML = text ? '<p class="' + cls + '">' + esc(text) + "</p>" : "";
    }
    function check(v) {
      if (!v.url) { say("gb-prov-warn", t("mdl-prov-url-needed", "Enter the server address.")); return false; }
      if (!v.model) { say("gb-prov-warn", t("mdl-prov-model-needed", "Choose the model.")); return false; }
      if (p && !v.key && !storedKey) { say("gb-prov-warn", t("mdl-prov-key-needed", "Paste the API key.")); return false; }
      return true;
    }
    function loadModels(manual) {
      var v = read();
      if (!v.url) {
        if (manual) setModelHint(t("mdl-prov-url-needed", "Enter the server address."), "gb-prov-warn");
        return Promise.resolve();
      }
      var stored = storedKey;
      if (!v.key && p && !stored) {
        if (manual) setModelHint(t("mdl-prov-key-needed", "Paste the API key."), "gb-prov-warn");
        return Promise.resolve();
      }
      var seq = ++loadSeq;
      if (fetchBtn) fetchBtn.disabled = true;
      setModelHint(t("mdl-km-fetching", "Fetching models…"), "");
      var req = { id: p ? p.id : "org", url: v.url };
      if (v.key) req.api_key = v.key;
      return C.json("/api/llm/accounts/models", { method: "POST", body: JSON.stringify(req) })
        .then(function (d) {
          if (seq !== loadSeq) return;
          var got = (d && d.models) || [];
          if (!got.length) {
            if (d && d.error) {
              setModelHint(t("mdl-km-fetch-fail", "Could not fetch the models (%e).").replace("%e", reason(d.error)), "gb-prov-warn");
            } else {
              setModelHint(t("mdl-km-empty", "The provider returned no models."), "gb-prov-warn");
            }
            return;
          }
          renderOptions(got, null);
          setModelHint("", "");
        })
        .catch(function (e) {
          if (seq !== loadSeq) return;
          if (e && e.status === 404) { setModelHint(t("mdl-km-unavailable", "Model discovery is not available on this server."), "gb-prov-warn"); return; }
          if (!manual && !v.key && !stored) return;
          var code = (e && (e.code || e.error || e.message)) || String(e);
          setModelHint(t("mdl-km-fetch-fail", "Could not fetch the models (%e).").replace("%e", reason(code)), "gb-prov-warn");
        })
        .then(function () { if (seq === loadSeq && fetchBtn) fetchBtn.disabled = false; });
    }
    if (fetchBtn) {
      fetchBtn.addEventListener("click", function () { loadModels(true); });
    }
    var urlEl = el.querySelector("#gbProvUrl");
    var keyEl = el.querySelector("#gbProvKey");
    var timer = null;
    function autoNow() {
      var v = read();
      if (v.url && (v.key || storedKey || !p)) loadModels(false);
    }
    function scheduleAuto() {
      if (typeof setTimeout !== "function" || typeof clearTimeout !== "function") { autoNow(); return; }
      clearTimeout(timer);
      timer = setTimeout(autoNow, 450);
    }
    if (urlEl && !p) {
      urlEl.addEventListener("input", scheduleAuto);
      urlEl.addEventListener("change", autoNow);
    }
    keyEl.addEventListener("input", scheduleAuto);
    keyEl.addEventListener("change", autoNow);
    if (savedEndpoint || p) {
      if (same && (storedKey || !p)) { loadModels(false); }
    }
    el.querySelector("#gbProvTest").addEventListener("click", function () {
      var v = read();
      if (!check(v)) return;
      say("", t("mdl-testing", "Testing…"));
      var body = { endpoint: v.test, model: v.model };
      if (v.key) body.api_key = v.key;
      C.json("/api/llm/config/test", { method: "POST", body: JSON.stringify(body) })
        .then(function (d) {
          if (d.reachable && d.model_responded) {
            say("gb-prov-ok", t("mdl-test-ok", "Reachable, latency %ms ms").replace("%ms", String(d.latency_ms || "?")));
            return d;
          } else {
            say("gb-prov-warn", t("mdl-test-fail", "Failed: %e").replace("%e", reason(d.error)) +
              (d.detail ? " " + t("mdl-prov-said", "The provider said:") + " " + d.detail : ""));
          }
        })
        .catch(function (e) {
          say("gb-prov-warn", t("mdl-test-fail", "Failed: %e").replace("%e", (e && e.message) || String(e)));
        });
      if (v.key || !p || storedKey) loadModels(false);
    });
    el.querySelector("#gbProvSave").addEventListener("click", function () {
      var v = read();
      if (!check(v)) return;
      var body = { mode: "own_key", endpoint: v.url, model: v.model };
      if (p) body.provider = p.id;
      if (v.key) body.api_key = v.key;
      C.saveConfig(body, el.querySelector("#gbProvSave"));
      el.querySelector("#gbProvKey").value = "";
    });
    var kmBox = el.querySelector("#gbProvKeyModels");
    if (window.GBSettingsKeyModels && typeof window.GBSettingsKeyModels.mount === "function") {
      window.GBSettingsKeyModels.mount(kmBox, {
        id: p ? p.id : "org", name: p ? p.name : t("mdl-prov-org-title", "Your organization's server"),
        keyOptional: !p, storedKey: function () { return storedKey; },
        url: function () { return read().url; }, key: function () { return read().key; }
      }, { t: t, esc: esc, json: C.json, reason: reason });
    } else {
      kmBox.innerHTML = '<p class="mdl-hint">' +
        esc(t("mdl-km-unavailable", "Model discovery is not available on this server.")) + "</p>";
    }
  }

  window.GBSettingsProviders = {
    render: function (detail, state, callbacks) {
      C = callbacks;
      S = state;
      renderOwnKey(detail);
    },
    list: P
  };
})();
