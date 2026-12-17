(() => {
  const canvas = document.getElementById('gaze');
  const ctx = canvas.getContext('2d');
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  if (!ctx) return;

  // Trace the inside edge of the engraved lids in the original print coordinates.
  const lids = new Path2D(
    'M708 412 C766 420 804 368 900 397 ' +
    'C963 416 1001 460 986 509 Q981 533 961 548 ' +
    'C906 582 747 527 708 412 Z'
  );

  // Both lids meet along the same curved seam. The lower lid travels much less.
  const upper = [766, 420, 804, 368, 900, 397, 975, 417, 1006, 476];
  const lower = [728, 470, 777, 512, 829, 536, 896, 566, 956, 576];
  const seam = [748, 476, 807, 506, 861, 517, 908, 527, 951, 538];

  function lidCurve(open, amount) {
    const points = open.map((v, i) => v + (seam[i] - v) * amount);
    const curve = new Path2D();
    curve.moveTo(708, 412);
    curve.bezierCurveTo(...points.slice(0, 6));
    curve.bezierCurveTo(...points.slice(6), 977, 531);
    return curve;
  }

  function drawLid(open, amount, isUpper) {
    const edge = lidCurve(open, amount);
    const skin = new Path2D(edge);
    const outside = isUpper ? 370 : 580;
    skin.lineTo(1020, outside);
    skin.lineTo(680, outside);
    skin.closePath();
    const shade = ctx.createLinearGradient(865, 375, 830, 546);
    shade.addColorStop(0, '#6e6d6a');
    shade.addColorStop(.55, '#b9b7b4');
    shade.addColorStop(1, '#888582');
    ctx.fillStyle = shade;
    ctx.fill(skin);
    ctx.save();
    ctx.clip(skin);
    const lines = isUpper ? 15 : 4;
    ctx.strokeStyle = '#121212';
    for (let i = 1; i < lines; ++i) {
      ctx.setLineDash(i % 3 ? [7, 3] : []);
      ctx.lineDashOffset = i * 3;
      ctx.lineWidth = 2 + i / lines;
      ctx.stroke(lidCurve(open, (i / lines) * amount));
    }
    ctx.restore();
    ctx.save();
    ctx.lineWidth = isUpper ? 8 : 3;
    ctx.strokeStyle = '#080809';
    ctx.shadowColor = 'black';
    ctx.shadowBlur = 8;
    ctx.shadowOffsetY = 4;
    ctx.stroke(edge);
    ctx.restore();
  }

  // Fixed paper fibres and breaks in the ink stay still as the eyeball rotates.
  function makeGrain() {
    const texture = document.createElement('canvas');
    texture.width = canvas.width;
    texture.height = canvas.height;
    const paper = texture.getContext('2d');
    const pixels = paper.createImageData(texture.width, texture.height);
    for (let i = 0; i < pixels.data.length; i += 4) {
      const light = Math.random() < .45;
      pixels.data[i] = pixels.data[i + 1] = pixels.data[i + 2] = light ? 236 : 0;
      pixels.data[i + 3] = Math.random() ** 3 * (light ? 70 : 112);
    }
    paper.putImageData(pixels, 0, 0);
    return texture;
  }

  let grain;
  function draw(x, y, focus, blink) {
    grain ??= makeGrain();
    ctx.save();
    ctx.translate(-680, -370);
    ctx.clip(lids);
    const cx = 851 + x;
    const cy = 448 + y;
    const shade = ctx.createRadialGradient(841, 458, 42, 841, 458, 158);
    shade.addColorStop(0, '#c3c1bd');
    shade.addColorStop(.68, '#aba9a6');
    shade.addColorStop(1, '#6b6969');
    ctx.fillStyle = shade;
    ctx.fillRect(680, 370, 340, 210);

    ctx.strokeStyle = ctx.fillStyle = '#080809';
    ctx.save();
    ctx.translate(cx, cy);
    // Orthographic projection of a circular iris on a sphere. Only the axis
    // along the gaze direction foreshortens when the eye turns away.
    const angle = Math.atan2(y, x);
    const cosine = Math.sqrt(1 - (x * x + y * y) / (137 * 137));
    ctx.scale(1, .86);
    ctx.rotate(angle);
    ctx.scale(cosine, 1);
    ctx.rotate(-angle);
    for (let r = 211; r > 81; r -= 13) {
      ctx.beginPath();
      ctx.lineWidth = Math.max(1.6, 4.6 - (r - 81) * .024);
      ctx.setLineDash(r > 120 ? [9, 3, 12, 2] : [29, 1.5]);
      ctx.ellipse(0, 0, r, r, 0, 0, 2 * Math.PI);
      ctx.stroke();
    }
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.arc(0, 0, 79, 0, 2 * Math.PI);
    ctx.fill();
    ctx.strokeStyle = '#c4c1bc';
    for (let r = 71; r > 29; r -= 10) {
      ctx.lineWidth = r > 50 ? 3.6 : 2.6;
      ctx.beginPath();
      ctx.ellipse(0, 0, r, r - 1, 0, 0, 2 * Math.PI);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.arc(0, 0, 26 + 9 * focus, 0, 2 * Math.PI);
    ctx.fill();
    ctx.restore();

    // The catchlight travels less than the pupil and stays under the lid shadow.
    ctx.fillStyle = '#dcdad6';
    ctx.beginPath();
    ctx.ellipse(832 + x * .68, 428 + y * .65, 11, 4.5, -.28, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillRect(847 + x * .68, 424 + y * .65, 4, 4);
    if (blink > 0) {
      drawLid(lower, blink, false);
      drawLid(upper, blink, true);
    }
    ctx.drawImage(grain, 680, 370);
    ctx.strokeStyle = '#070708';
    ctx.lineWidth = 3;
    ctx.shadowColor = 'black';
    ctx.shadowBlur = 11;
    ctx.shadowOffsetY = 7;
    ctx.stroke(lids);
    ctx.restore();
  }

  let frame, timer, previous, blinkAt, autoAt;
  let cursor, transition;
  let pose = [0, 0, 0];
  let sequence = [];

  function scan() {
    const side = Math.random() < .5 ? 1 : -1;
    const distance = () => 42 + Math.random() * 18;
    // Each stop gives the gaze offset, pupil focus, travel time and dwell in ms.
    return [
      [side * distance(), -17, 0, 195, 680 + Math.random() * 400],
      [-side * distance(), 12, 0, 250, 830 + Math.random() * 420],
      [-side * 27, 27, 0, 165, 540],
      [0, 0, 0, 205, 0],
      [0, 0, 1, 480, 2200]
    ];
  }

  const ease = t => t * t * t * (10 + t * (6 * t - 15));
  const blinkDelay = () => 3400 + Math.random() * 4600;

  function wake() {
    clearTimeout(timer);
    if (frame == null) frame = requestAnimationFrame(tick);
  }

  function follow(dt) {
    // Project the cursor into print coordinates, accounting for cropping and zoom.
    const rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return false;
    const dx = ((cursor.x - rect.left) * canvas.width / rect.width - 171) / 225;
    const dy = ((cursor.y - rect.top) * canvas.height / rect.height - 78) / 185;
    const scale = 1 / Math.hypot(1, dx, dy);
    const target = [65 * dx * scale, (37 * dy + 8 * dx) * scale, .25 + .65 * scale];
    const blend = 1 - Math.exp(-dt / 62);
    pose = pose.map((v, i) => v + (target[i] - v) * blend);
    return pose.some((v, i) => Math.abs(target[i] - v) > (i === 2 ? .005 : .2));
  }

  function tick(now) {
    frame = null;
    const dt = Math.max(1, Math.min(40, now - previous));
    previous = now;
    let moving = false;
    if (cursor && now < autoAt) {
      moving = follow(dt);
    } else if (now >= autoAt) {
      cursor = null;
      if (!transition) {
        if (!sequence.length) sequence = scan();
        const [x, y, focus, travel, dwell] = sequence.shift();
        transition = { start: now, from: pose, to: [x, y, focus], travel, dwell };
      }
      const { start, from, to, travel, dwell } = transition;
      const t = Math.min(1, (now - start) / travel);
      pose = from.map((v, i) => v + (to[i] - v) * ease(t));
      moving = t < 1;
      if (!moving) {
        transition = null;
        autoAt = now + dwell;
      }
    }

    // Blink independently of the gaze, including during cursor tracking.
    const age = now - blinkAt;
    let blink = 0;
    if (age >= 300) blinkAt = now + blinkDelay();
    else if (age >= 0) {
      blink = age < 95 ? ease(age / 95) : age < 140 ? 1 : ease((300 - age) / 160);
    }
    draw(...pose, blink);
    if (moving || now >= blinkAt) wake();
    else timer = setTimeout(wake, Math.max(0, Math.min(autoAt, blinkAt) - now));
  }

  function track(event) {
    if (document.hidden || reduced.matches || event.pointerType === 'touch') return;
    cursor = { x: event.clientX, y: event.clientY };
    autoAt = performance.now() + 2500;
    transition = null;
    sequence.length = 0;
    wake();
  }

  function syncMotion() {
    cancelAnimationFrame(frame);
    clearTimeout(timer);
    frame = cursor = transition = null;
    if (document.hidden || reduced.matches) return;
    pose = [0, 0, 0];
    sequence = [];
    previous = performance.now();
    autoAt = previous + 600;
    blinkAt = previous + blinkDelay();
    wake();
  }

  document.addEventListener('pointermove', track, { passive: true });
  document.documentElement.addEventListener('pointerleave', () => {
    if (!cursor) return;
    cursor = null;
    autoAt = performance.now() + 350;
    wake();
  });
  window.addEventListener('resize', () => { if (cursor) wake(); });
  reduced.addEventListener('change', syncMotion);
  document.addEventListener('visibilitychange', syncMotion);
  syncMotion();
})();
