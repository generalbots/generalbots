document.addEventListener('DOMContentLoaded', async () => {
  await loadCatalogProducts();
  const email = localStorage.getItem('management_email') || '';
  const emailEl = document.getElementById('sidebar-email');
  const avatarEl = document.getElementById('sidebar-avatar');
  if (emailEl) emailEl.textContent = email;
  if (avatarEl && email) {
    avatarEl.textContent = email[0].toUpperCase();
    avatarEl.title = email;
  }

  const params = new URLSearchParams(location.search);
  const calc = params.get('calc') === '1';

  if (!calc) {
    const pathParts = window.location.pathname.split('/').filter(Boolean);
    const cat = pathParts.length > 1 ? pathParts[pathParts.length - 1] : params.get('cat');

    if (cat === 'machines') {
      window.location.replace('/machines');
      return;
    }

    if (cat === 'print3d') {
      window.location.replace('/print3d');
      return;
    }

    const catLabels = {
      compute: 'Virtual Machines',
      gpu: 'GPU Computing',
      storage: 'Object Storage',
      comms: 'Phone Numbers',
      domains: 'Domains',
    };
    const topbarLabel = document.getElementById('topbar-cat-label');
    if (topbarLabel && cat && catLabels[cat]) {
      topbarLabel.textContent = catLabels[cat];
    }

    if (cat && CAT_MAP[cat]) {
      renderRight(CAT_MAP[cat]);
    } else {
      renderStoreLanding();
    }
  } else {
    var right = document.getElementById('store-right');
    if (right) right.style.display = 'none';
    setTimeout(function() {
      var shell = document.getElementById('calc-shell');
      if (shell) shell.style.display = 'block';
      currentProfile = null;
      document.querySelectorAll('.calc-prof-btn').forEach(function(b) { setCalculatorChoice(b, false); });
      var rec = document.getElementById('calc-recommend');
      if (rec) rec.textContent = gbT('cloud-store-profile-select', 'Select a profile for personalized recommendations');
      calcUpdate();
      var anchor = location.hash === '#calc-llm-grid' ? document.getElementById('calc-llm-grid') : null;
      if (anchor) {
        anchor.scrollIntoView({ behavior: 'smooth', block: 'center' });
      } else {
        shell.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }
    }, 300);
  }
});
