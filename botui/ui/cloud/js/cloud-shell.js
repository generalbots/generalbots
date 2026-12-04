(function () {
  'use strict';

  var SHARED_STYLES = [
    '/cloud/css/cloud-layout.css',
    '/cloud/css/cloud-components.css',
    '/cloud/css/cloud-forms-utilities.css'
  ];

  var head = document.head;
  if (!head) return;

  SHARED_STYLES.forEach(function (href) {
    if (head.querySelector('link[data-cloud-shell][href="' + href + '"]')) return;
    var link = document.createElement('link');
    link.rel = 'stylesheet';
    link.href = href;
    link.setAttribute('data-cloud-shell', '');
    head.appendChild(link);
  });
})();
