// Click a screenshot to see it full size. Click anywhere, or press Esc, to close.
const box = document.getElementById("lightbox");
const big = box.querySelector("img");

document.querySelectorAll(".shot img").forEach((img) => {
  img.tabIndex = 0;
  img.setAttribute("role", "button");
  const open = () => {
    big.src = img.currentSrc || img.src;
    big.alt = img.alt;
    box.showModal();
  };
  img.addEventListener("click", open);
  img.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      open();
    }
  });
});

box.addEventListener("click", () => box.close());
