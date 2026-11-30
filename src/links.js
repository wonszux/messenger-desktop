(() => {
  // Leave native navigation, modifiers, target=_blank and window.open intact.
  function interceptBlob(event) {
    if (event.defaultPrevented || (event.type === 'auxclick' && event.button !== 1)) return;
    const link = event.composedPath().find(node => node.tagName === 'A' && node.href);
    if (!link || link.hasAttribute('download') || link.protocol !== 'blob:') return;
    event.preventDefault();
    event.stopImmediatePropagation();
    const download = document.createElement('a');
    download.href = link.href;
    download.download = '';
    document.documentElement.appendChild(download);
    download.click();
    download.remove();
  }
  document.addEventListener('click', interceptBlob, true);
  document.addEventListener('auxclick', interceptBlob, true);
})();