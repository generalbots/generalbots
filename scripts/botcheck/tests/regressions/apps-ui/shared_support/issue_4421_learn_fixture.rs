//! Deterministic in-memory Learn durability fixture for #4421.

#[derive(Clone, Debug)]
pub struct Course {
    pub id: &'static str,
    org: Option<&'static str>,
    published: bool,
    created_by: &'static str,
    lessons: Vec<(&'static str, i32)>,
    duration_minutes: i32,
}

#[derive(Clone, Debug)]
pub struct EnrollmentRow {
    pub id: &'static str,
    user: &'static str,
    course: &'static str,
    pub completed_at: Option<i32>,
}

#[derive(Clone, Debug)]
pub struct LessonRow {
    pub user: &'static str,
    course: &'static str,
    lesson: &'static str,
    pub status: &'static str,
    completed_at: Option<i32>,
    last_accessed_at: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    courses: Vec<Course>,
    pub enrollments: Vec<EnrollmentRow>,
    pub progress: Vec<LessonRow>,
    pub certificates: Vec<(&'static str, &'static str)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    NotFound,
    Unavailable,
}

impl Failure {
    pub fn status(&self) -> u16 {
        match self {
            Self::NotFound => 404,
            Self::Unavailable => 503,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProgressView {
    pub lesson_count: usize,
    pub lessons_completed: usize,
    pub percent: f32,
    pub current_lesson: Option<&'static str>,
    pub current_order: Option<i32>,
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub hours_learned: f32,
    pub courses_completed: usize,
    pub courses_in_progress: usize,
    pub courses_total: usize,
    pub streak: Option<u32>,
    pub unavailable: [&'static str; 4],
}

pub struct Service {
    pub store: Store,
    now: i32,
    pub cache: Vec<&'static str>,
}

impl Service {
    pub fn restarted(store: Store) -> Self {
        Self {
            store,
            now: 100,
            cache: Vec::new(),
        }
    }

    pub fn courses_for(
        &mut self,
        user: &'static str,
        workspace: Option<&'static str>,
    ) -> Vec<Course> {
        self.cache.clear();
        let visible: Vec<Course> = self
            .store
            .courses
            .iter()
            .filter(|course| {
                (course.published || course.created_by == user)
                    && (course.org.is_none() || course.org == workspace)
            })
            .cloned()
            .collect();
        self.cache.extend(visible.iter().map(|course| course.id));
        visible
    }

    pub fn enroll(
        &mut self,
        user: &'static str,
        course_id: &'static str,
        workspace: Option<&'static str>,
    ) -> Result<&'static str, Failure> {
        if !self
            .courses_for(user, workspace)
            .iter()
            .any(|course| course.id == course_id)
        {
            return Err(Failure::NotFound);
        }
        if let Some(existing) = self
            .store
            .enrollments
            .iter()
            .find(|row| row.user == user && row.course == course_id)
        {
            return Ok(existing.id);
        }
        let id = match course_id {
            "course-a" => "enroll-a",
            "course-b" => "enroll-b",
            _ => "enroll-c",
        };
        self.store.enrollments.push(EnrollmentRow {
            id,
            user,
            course: course_id,
            completed_at: None,
        });
        Ok(id)
    }

    pub fn record_lesson(
        &mut self,
        user: &'static str,
        course_id: &'static str,
        lesson_id: &'static str,
        completed: bool,
        fail_write: bool,
    ) -> Result<(), Failure> {
        let snapshot = self.store.clone();
        let result = self.apply_lesson(user, course_id, lesson_id, completed);
        if fail_write || result.is_err() {
            self.store = snapshot;
            return result.and(Err(Failure::Unavailable));
        }
        result
    }

    fn apply_lesson(
        &mut self,
        user: &'static str,
        course_id: &'static str,
        lesson_id: &'static str,
        completed: bool,
    ) -> Result<(), Failure> {
        let course = self
            .store
            .courses
            .iter()
            .find(|course| course.id == course_id)
            .cloned()
            .ok_or(Failure::NotFound)?;
        let Some((_, order)) = course.lessons.iter().find(|(id, _)| *id == lesson_id) else {
            return Err(Failure::NotFound);
        };
        let order = *order;
        self.now += 1;
        let now = self.now;
        let existing_index =
            self.store.progress.iter().position(|row| {
                row.user == user && row.course == course_id && row.lesson == lesson_id
            });
        match existing_index {
            Some(index) => {
                let row = &mut self.store.progress[index];
                if completed {
                    row.status = "completed";
                    row.completed_at = row.completed_at.or(Some(now));
                } else if row.status != "completed" {
                    row.status = "in_progress";
                    row.completed_at = None;
                }
                row.last_accessed_at = now;
            }
            None => self.store.progress.push(LessonRow {
                user,
                course: course_id,
                lesson: lesson_id,
                status: if completed {
                    "completed"
                } else {
                    "in_progress"
                },
                completed_at: if completed { Some(now) } else { None },
                last_accessed_at: now,
            }),
        }
        let completed_ids: Vec<&'static str> = self
            .store
            .progress
            .iter()
            .filter(|row| user == row.user && course_id == row.course && row.status == "completed")
            .map(|row| row.lesson)
            .collect();
        let target = if completed {
            course
                .lessons
                .iter()
                .find(|(id, item_order)| *item_order > order && !completed_ids.contains(id))
                .or_else(|| {
                    course
                        .lessons
                        .iter()
                        .find(|(id, _)| !completed_ids.contains(id))
                })
                .map(|(id, _)| *id)
        } else {
            Some(lesson_id)
        };
        if let Some(target) = target {
            let unchanged_completed = self.store.progress.iter().any(|row| {
                row.user == user
                    && row.course == course_id
                    && row.lesson == target
                    && row.status == "completed"
            });
            if target != lesson_id || !completed {
                if !unchanged_completed {
                    let target_index = self.store.progress.iter().position(|row| {
                        row.user == user && row.course == course_id && row.lesson == target
                    });
                    match target_index {
                        Some(index) => {
                            let row = &mut self.store.progress[index];
                            if row.status != "completed" {
                                row.status = "in_progress";
                                row.completed_at = None;
                            }
                            row.last_accessed_at = now;
                        }
                        None => self.store.progress.push(LessonRow {
                            user,
                            course: course_id,
                            lesson: target,
                            status: "in_progress",
                            completed_at: None,
                            last_accessed_at: now,
                        }),
                    }
                }
            }
            for row in self.store.progress.iter_mut().filter(|row| {
                row.user == user
                    && row.course == course_id
                    && row.lesson != target
                    && row.status == "in_progress"
            }) {
                row.status = "not_started";
            }
        }
        let view = self.progress_for(user, course_id);
        if let Some(enrollment) = self
            .store
            .enrollments
            .iter_mut()
            .find(|row| row.user == user && row.course == course_id)
        {
            if view.percent >= 100.0 {
                enrollment.completed_at = enrollment.completed_at.or(Some(now));
            }
        }
        if view.percent >= 100.0
            && !self
                .store
                .certificates
                .iter()
                .any(|(learner, course)| *learner == user && *course == course_id)
        {
            self.store.certificates.push((user, course_id));
        }
        Ok(())
    }

    pub fn progress_for(&self, user: &'static str, course_id: &'static str) -> ProgressView {
        let course = match self
            .store
            .courses
            .iter()
            .find(|course| course.id == course_id)
        {
            Some(course) => course,
            None => {
                return ProgressView {
                    lesson_count: 0,
                    lessons_completed: 0,
                    percent: 0.0,
                    current_lesson: None,
                    current_order: None,
                }
            }
        };
        let rows: Vec<&LessonRow> = self
            .store
            .progress
            .iter()
            .filter(|row| row.user == user && row.course == course_id)
            .collect();
        let completed = rows.iter().filter(|row| row.status == "completed").count();
        let percent = completed as f32 * 100.0 / course.lessons.len().max(1) as f32;
        let current = if completed == course.lessons.len() {
            None
        } else {
            rows.iter()
                .filter(|row| row.status == "in_progress")
                .max_by_key(|row| row.last_accessed_at)
                .or_else(|| rows.iter().max_by_key(|row| row.last_accessed_at))
                .map(|row| row.lesson)
                .or_else(|| {
                    course
                        .lessons
                        .iter()
                        .find(|(id, _)| {
                            !rows
                                .iter()
                                .any(|row| row.lesson == *id && row.status == "completed")
                        })
                        .map(|(id, _)| *id)
                })
        };
        let current_order = current.and_then(|id| {
            course
                .lessons
                .iter()
                .find(|(lesson, _)| *lesson == id)
                .map(|(_, order)| *order)
        });
        ProgressView {
            lesson_count: course.lessons.len(),
            lessons_completed: completed,
            percent,
            current_lesson: current,
            current_order,
        }
    }

    pub fn summary(&mut self, user: &'static str, workspace: Option<&'static str>) -> Summary {
        let courses = self.courses_for(user, workspace);
        let total = courses.len();
        let mut completed = 0;
        let mut in_progress = 0;
        let mut minutes = 0;
        for course in &courses {
            if self
                .store
                .enrollments
                .iter()
                .any(|row| row.user == user && row.course == course.id)
            {
                let view = self.progress_for(user, course.id);
                if view.percent >= 100.0 {
                    completed += 1;
                    minutes += course.duration_minutes;
                } else {
                    in_progress += 1;
                }
            }
        }
        Summary {
            hours_learned: minutes as f32 / 60.0,
            courses_completed: completed,
            courses_in_progress: in_progress,
            courses_total: total,
            streak: None,
            unavailable: ["streak", "longest_streak", "avg_session", "badges"],
        }
    }
}

pub fn synthetic_store() -> Store {
    Store {
        courses: vec![
            Course {
                id: "course-a",
                org: None,
                published: true,
                created_by: "author",
                lessons: vec![("lesson-1", 1), ("lesson-2", 2), ("lesson-3", 3)],
                duration_minutes: 30,
            },
            Course {
                id: "course-b",
                org: Some("workspace-1"),
                published: true,
                created_by: "author",
                lessons: vec![("b-lesson-1", 1)],
                duration_minutes: 10,
            },
            Course {
                id: "draft",
                org: Some("workspace-1"),
                published: false,
                created_by: "author",
                lessons: vec![("draft-lesson-1", 1)],
                duration_minutes: 10,
            },
        ],
        ..Store::default()
    }
}
