$colors = @{quiet='#368aff';balanced='#f8f8fb';performance='#ff3038';custom='#e757ff'}
$paths = @{
 moon='<path d="M18 16.7A7.5 7.5 0 0 1 7.3 6 7.5 7.5 0 1 0 18 16.7Z"/>'
 microphone='<rect x="9" y="3" width="6" height="12" rx="3"/><path d="M6 11a6 6 0 0 0 12 0M12 17v4M9 21h6"/>'
 camera='<rect x="3" y="6" width="13" height="12" rx="2"/><path d="m16 10 5-3v10l-5-3"/>'
 touchpad='<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 15h18M12 15v5"/>'
 airplane='<path d="m3 11 7 2 5-9 2 1-2 9 6 3-1 2-7-2-5 4-1-1 2-6-6-1Z"/>'
 lock='<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>'
 keyboard='<rect x="3" y="8" width="18" height="12" rx="2"/><path d="M6 11h1m3 0h1m3 0h1m3 0h1M6 15h1m3 0h1m3 0h1m3 0h1M8 18h8M12 2v3M6 4l2 2m10-2-2 2"/>'
 brightness='<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M19.1 4.9l-1.4 1.4M6.3 17.7l-1.4 1.4"/>'
 refresh60='<rect x="3" y="4" width="18" height="14" rx="2"/><text x="12" y="14" fill="currentColor" stroke="none" font-size="7" font-family="Arial" text-anchor="middle">60</text><path d="M9 21h6m-3-3v3"/>'
 refresh144='<rect x="3" y="4" width="18" height="14" rx="2"/><text x="12" y="14" fill="currentColor" stroke="none" font-size="6" font-family="Arial" text-anchor="middle">144</text><path d="M9 21h6m-3-3v3"/>'
}
foreach($mode in $colors.Keys){
 foreach($name in $paths.Keys){
  $svg='<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="'+$colors[$mode]+'" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">'+$paths[$name]+'</svg>'
  Set-Content -LiteralPath "assets/icons/$mode-$name.svg" -Value $svg -Encoding utf8
 }
}
