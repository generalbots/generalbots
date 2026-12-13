"use strict";

/* #3483 — compose schedule helpers, split out of 01_compose.js. */

  function mailScheduleT(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function toggleScheduleMenu() {
    var menu = document.getElementById("schedule-menu");
    if (menu) {
      menu.classList.toggle("show");
    }
  }

  function scheduleSend(option) {
    var date = new Date();
    switch (option) {
      case "tomorrow-morning":
        date.setDate(date.getDate() + 1);
        date.setHours(8, 0, 0, 0);
        break;
      case "tomorrow-afternoon":
        date.setDate(date.getDate() + 1);
        date.setHours(13, 0, 0, 0);
        break;
      case "monday":
        var daysUntilMonday = (8 - date.getDay()) % 7 || 7;
        date.setDate(date.getDate() + daysUntilMonday);
        date.setHours(8, 0, 0, 0);
        break;
    }
    confirmScheduleSend(date);
    toggleScheduleMenu();
  }

  function openCustomSchedule() {
    toggleScheduleMenu();
    var today = new Date().toISOString().split("T")[0];
    var dateInput = document.getElementById("schedule-date");
    if (dateInput) {
      dateInput.min = today;
      dateInput.value = today;
    }
    var modal = document.getElementById("schedule-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function closeScheduleModal() {
    var modal = document.getElementById("schedule-modal");
    if (modal && modal.close) {
      modal.close();
    }
  }

  function confirmSchedule() {
    var dateInput = document.getElementById("schedule-date");
    var timeInput = document.getElementById("schedule-time");
    if (!dateInput || !timeInput || !dateInput.value || !timeInput.value) {
      if (typeof window.showNotification === "function") {
        window.showNotification(mailScheduleT("mail-schedule-date-required", "Please select a date and time"), "error");
      }
      return;
    }
    var scheduledDate = new Date(dateInput.value + "T" + timeInput.value);
    if (isNaN(scheduledDate.getTime())) {
      if (typeof window.showNotification === "function") {
        window.showNotification(mailScheduleT("mail-schedule-datetime-invalid", "Please select a valid date and time"), "error");
      }
      return;
    }
    confirmScheduleSend(scheduledDate);
    closeScheduleModal();
  }

  function confirmScheduleSend(date) {
    var form = document.getElementById("compose-form");
    if (!form) return;
    var input = document.createElement("input");
    input.type = "hidden";
    input.name = "scheduled_at";
    input.value = date.toISOString();
    form.appendChild(input);
    prepareSubmit();
    form.requestSubmit();
  }
